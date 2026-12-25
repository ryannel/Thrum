//! The moving half of a glTF model: its skeleton, skin and clips.
//!
//! A clip in glTF moves nodes, and a mesh follows them by skinning or by hanging from one. Both
//! become one skin here: a mesh that hangs from a moving node follows that joint alone. Joint
//! zero stands still at the model's origin, so a model may move its own root as it likes.
//!
//! Clips are resampled evenly, both ends included, at [`SAMPLE_RATE`]. A mirrored node (negative
//! scale) keeps positive joint scales: its mirror is passed down to its children and vertices.
//!
//! The rest of the skeleton is the pose the skin was bound in. The model at rest is the static
//! mesh, which [`crate::mesh`] cooks from the same file.

use std::collections::BTreeMap;
use std::path::Path;

use glam::{Mat3, Mat4, Quat, Vec3};
use thrum_asset::animation::{
    CLIP_MAGIC, Clip, Joint, JointTransform, LocomotionParts, LoopRecord, MAX_JOINTS, NAME_BYTES,
    ROOT_PARENT, SKIN_MAGIC, Skeleton, Skin, SkinVertex, SkinnedProduct,
};
use thrum_asset::layout::{Submesh, mesh_tag};
use thrum_asset::{ContentHash, ProductBytes};

use crate::CookError;
use crate::animation::{AnimationCookReport, influences};
use crate::cloth::{Cloth, ClothFound, only_a_figure};
use crate::material::Model;
use crate::weld::{Became, Run};
use crate::write::ContainerWriter;

pub(crate) mod borrowed;
pub(crate) mod pose;

/// Version of this recipe: the BLAKE3 digest of the pinned products
/// `cooker_identity_golden_model_rig` cooks.
pub(crate) const VERSION: &str = "4b4d3d0e28a42ce7038fd4fa822b8bf1750bc668b97b4793a5e9f24204a38f4c";
/// Clip samples in a second. Playback interpolates between them.
const SAMPLE_RATE: f32 = 30.0;
/// The smallest joint scale a skeleton holds.
const LEAST_SCALE: f32 = 0.0001;
/// How far a joint's bind may be from a turn, a move and a stretch before the cook says so.
const SKEW: f32 = 0.02;

/// The cooked products of one moving model.
pub(crate) struct Rig {
    pub(crate) skeleton: Vec<u8>,
    pub(crate) skin: Vec<u8>,
    /// One product for each of [`Model::clips`].
    pub(crate) clips: Vec<Vec<u8>>,
    /// The gaits a figure walks by, of a model whose clips are named for them.
    pub(crate) figure: Option<Vec<u8>>,
    /// What was made of each of [`Model::cloths`], of a model whose clips are named for gaits.
    pub(crate) cloths: Vec<Cloth>,
    /// The joints' names.
    pub(crate) names: Vec<String>,
    /// What the file asks for that is drawn another way, one sentence each.
    pub(crate) notes: Vec<String>,
    /// Which vertex of the skin each of the file's became.
    pub(crate) became: Became<SkinVertex>,
}

/// One clip of the file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClipName {
    /// The author's name, or `clip <index>` for a clip without one. No two clips share a name.
    pub(crate) name: String,
    /// Index of the glTF animation.
    animation: usize,
    /// The file it is borrowed from, by its place in [`Model::motion`], when it is not the model's.
    from: Option<usize>,
}

/// Why the cook leaves something of a file's clips out.
#[derive(Clone, Debug)]
pub(crate) struct ClipNote {
    /// The clip, or `None` where it is about them all.
    pub(crate) clip: Option<String>,
    pub(crate) why: String,
}

/// A joint: a node that moves, or one that a joint hangs from.
struct Bone {
    node: usize,
    parent: usize,
    still: Local,
    /// The turn that a pair of negative scales amounts to.
    turn: Quat,
    signs: Vec3,
    /// -1 when the node and everything above it mirror, else 1.
    parity: f32,
}

/// Translation, rotation and scale as the file has them.
#[derive(Clone, Copy)]
struct Local(Vec3, Quat, Vec3);

impl Local {
    fn of(node: &gltf::Node<'_>) -> Self {
        let (translation, rotation, scale) = node.transform().decomposed();
        Self(translation.into(), Quat::from_array(rotation), scale.into())
    }

    fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.2, self.1.normalize(), self.0)
    }
}

impl Bone {
    /// This joint's transform with positive scales, below a parent whose mirror is `above`.
    fn transform(&self, local: Local, above: f32) -> JointTransform {
        JointTransform {
            translation: (local.0 * above).to_array(),
            rotation: (unit(local.1) * self.turn).normalize().to_array(),
            scale: (local.2 * self.signs)
                .max(Vec3::splat(LEAST_SCALE))
                .to_array(),
        }
    }
}

fn unit(rotation: Quat) -> Quat {
    if rotation.is_finite() && rotation.length_squared() > 1e-12 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}

/// How the scene's nodes become joints.
struct Layout {
    /// Joints from 1 on, each after its parent. Joint 0 is the origin.
    bones: Vec<Bone>,
    joint_of: BTreeMap<usize, usize>,
    /// Each mesh node with the joint it hangs from and its place there.
    meshes: Vec<(usize, usize, Mat4)>,
}

impl Layout {
    fn read(document: &gltf::Gltf, clips: &[ClipName]) -> Self {
        let count = document.nodes().len();
        let mut marks = Marks {
            animated: vec![false; count],
            joints: vec![false; count],
            bones: vec![false; count],
        };
        let animations: Vec<_> = document.animations().collect();
        for clip in clips.iter().filter(|clip| clip.from.is_none()) {
            for channel in animations[clip.animation].channels() {
                if channel.target().property() != gltf::animation::Property::MorphTargetWeights {
                    marks.animated[channel.target().node().index()] = true;
                }
            }
        }
        for node in document.nodes().filter(draws) {
            for joint in node.skin().iter().flat_map(gltf::Skin::joints) {
                marks.joints[joint.index()] = true;
            }
        }
        let mut layout = Self {
            bones: Vec::new(),
            joint_of: BTreeMap::new(),
            meshes: Vec::new(),
        };
        for node in scene_nodes(document) {
            marks.mark(&node);
            layout.hang(&node, (0, 1.0, Mat4::IDENTITY), &marks.bones);
        }
        layout
    }

    fn hang(&mut self, node: &gltf::Node<'_>, above: (usize, f32, Mat4), bones: &[bool]) {
        let (parent, parity, offset) = above;
        let local = Local::of(node);
        let here = if bones[node.index()] {
            let signs = local.2.signum();
            let mirror = signs.x * signs.y * signs.z;
            self.bones.push(Bone {
                node: node.index(),
                parent,
                still: local,
                turn: half_turn(signs * mirror),
                signs,
                parity: parity * mirror,
            });
            self.joint_of.insert(node.index(), self.bones.len());
            (self.bones.len(), parity * mirror, Mat4::IDENTITY)
        } else {
            (parent, parity, offset * local.matrix())
        };
        if draws(node) {
            self.meshes.push((node.index(), here.0, here.2));
        }
        for child in node.children() {
            self.hang(&child, here, bones);
        }
    }

    fn parity(&self, joint: usize) -> f32 {
        joint
            .checked_sub(1)
            .map_or(1.0, |index| self.bones[index].parity)
    }
}

/// The turn whose matrix is this diagonal of one or no pair of negative signs.
fn half_turn(diagonal: Vec3) -> Quat {
    match diagonal.cmplt(Vec3::ZERO).bitmask() {
        0b110 => Quat::from_xyzw(1.0, 0.0, 0.0, 0.0),
        0b101 => Quat::from_xyzw(0.0, 1.0, 0.0, 0.0),
        0b011 => Quat::from_xyzw(0.0, 0.0, 1.0, 0.0),
        _ => Quat::IDENTITY,
    }
}

fn scene_nodes(document: &gltf::Gltf) -> impl Iterator<Item = gltf::Node<'_>> {
    document
        .default_scene()
        .or_else(|| document.scenes().next())
        .into_iter()
        .flat_map(|scene| scene.nodes())
}

fn draws(node: &gltf::Node<'_>) -> bool {
    node.mesh().is_some_and(|mesh| {
        mesh.primitives()
            .any(|primitive| primitive.mode() == gltf::mesh::Mode::Triangles)
    })
}

/// Whether the scene of `document` has a triangle mesh.
pub(crate) fn draws_anything(document: &gltf::Gltf) -> bool {
    !Layout::read(document, &[]).meshes.is_empty()
}

/// Which nodes have to be joints.
struct Marks {
    animated: Vec<bool>,
    joints: Vec<bool>,
    bones: Vec<bool>,
}

impl Marks {
    /// Mark `node` and everything below it. Returns whether anything drawn follows it, and
    /// whether it is a joint: a skin names it, a clip moves it with something drawn, or a joint
    /// hangs from it.
    fn mark(&mut self, node: &gltf::Node<'_>) -> (bool, bool) {
        let index = node.index();
        let mut followed = self.joints[index] || draws(node);
        let mut bone = false;
        for child in node.children() {
            let (child_followed, child_bone) = self.mark(&child);
            followed |= child_followed;
            bone |= child_bone;
        }
        bone |= self.joints[index] || (self.animated[index] && followed);
        self.bones[index] = bone;
        (followed, bone)
    }
}

/// The author's name for `animation`, or `clip <index>` for one without.
fn clip_name(animation: &gltf::Animation<'_>) -> String {
    let name = animation.name().map(str::trim);
    name.filter(|name| !name.is_empty())
        .map_or_else(|| format!("clip {}", animation.index()), str::to_owned)
}

/// The names of the clips of `document` that are not among `clips`.
pub(crate) fn clips_left_out(document: &gltf::Gltf, clips: &[ClipName]) -> Vec<String> {
    let kept = |index: usize| {
        let mut own = clips.iter().filter(|clip| clip.from.is_none());
        own.any(|clip| clip.animation == index)
    };
    let animations = document.animations();
    let left = animations.filter(|animation| !kept(animation.index()));
    left.map(|animation| clip_name(&animation)).collect()
}

/// What `document` rests in that Thrum leaves out: a shape with a weight.
pub(crate) fn resting_shapes(document: &gltf::Gltf) -> Vec<String> {
    let mut nodes: Vec<_> = scene_nodes(document).collect();
    let mut notes = Vec::new();
    while let Some(node) = nodes.pop() {
        nodes.extend(node.children());
        let Some(mesh) = node.mesh().filter(|_| draws(&node)) else {
            continue;
        };
        // A node's own weights stand in for those of its mesh.
        let weights = node.weights().or_else(|| mesh.weights()).unwrap_or(&[]);
        let shaped = mesh.primitives().any(|part| part.morph_targets().len() > 0);
        if shaped && weights.iter().any(|weight| *weight != 0.0) {
            let label = node.name().or_else(|| mesh.name()).map_or_else(
                || format!("node {}", node.index()),
                |name| format!("'{name}'"),
            );
            notes.push(format!(
                "the mesh of {label} rests with a shape applied (a morph target with a weight), \
                 and Thrum draws it without; apply the shape to the mesh and export again"
            ));
        }
    }
    notes
}

/// The clips of `document` that move something Thrum can move, and what is left out.
pub(crate) fn clips(document: &gltf::Gltf, notes: &mut Vec<ClipNote>) -> Vec<ClipName> {
    let mut clips = Vec::<ClipName>::new();
    for animation in document.animations() {
        let index = animation.index();
        let mut name = clip_name(&animation);
        let morphs = |channel: &gltf::animation::Channel<'_>| {
            channel.target().property() == gltf::animation::Property::MorphTargetWeights
        };
        if animation.channels().any(|channel| morphs(&channel)) {
            notes.push(ClipNote {
                clip: Some(name.clone()),
                why: format!(
                    "clip '{name}' changes a mesh's shape by morph targets, which Thrum does not \
                     play; animate it with bones or moving parts instead"
                ),
            });
        }
        if animation.channels().all(|channel| morphs(&channel)) {
            continue;
        }
        if clips.iter().any(|clip| clip.name == name) {
            let plain = name.clone();
            let free = (2..).map(|copy| format!("{plain} {copy}"));
            name = free
                .into_iter()
                .find(|name| clips.iter().all(|clip| clip.name != *name))
                .unwrap_or(plain);
        }
        clips.push(ClipName {
            name,
            animation: index,
            from: None,
        });
    }
    if clips.is_empty() {
        return clips;
    }
    let layout = Layout::read(document, &clips);
    if layout.bones.len() >= MAX_JOINTS {
        notes.push(ClipNote {
            clip: None,
            why: format!(
                "its clips move {} joints and Thrum plays at most {}, so it stands still; remove \
                 helper bones and export again",
                layout.bones.len(),
                MAX_JOINTS - 1
            ),
        });
        clips.clear();
    } else if layout.meshes.is_empty() {
        clips.clear();
    }
    clips
}

/// The name a node's mesh is cloth by: the node's own, or else its mesh's.
fn cloth_name<'n>(node: &gltf::Node<'n>) -> Option<&'n str> {
    let names = [node.name(), node.mesh().and_then(|mesh| mesh.name())];
    let named = |name: &&str| crate::cloth::fabric(name).is_some();
    names.into_iter().flatten().map(str::trim).find(named)
}

/// The names of the meshes of `document` that are cloth.
pub(crate) fn cloths(document: &gltf::Gltf, clips: &[ClipName]) -> Vec<String> {
    let mut found = Vec::<String>::new();
    for (node, ..) in Layout::read(document, clips).meshes {
        if let Some(name) = document
            .nodes()
            .nth(node)
            .and_then(|node| cloth_name(&node))
        {
            let name = crate::figure::title(name);
            if !found.contains(&name) {
                found.push(name);
            }
        }
    }
    found
}

/// What the cook makes of each cloth of the model at `path`. It hangs on an idle and streams at a
/// gait, so a model without those has none.
pub(crate) fn found_cloths(path: &Path, model: &Model) -> Result<Vec<ClothFound>, CookError> {
    if model.cloths.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(why) = crate::figure::lacks(&model.clip_names(), model.figure.as_ref()) {
        let left = |name: &String| ClothFound::left(name, only_a_figure(why));
        return Ok(model.cloths.iter().map(left).collect());
    }
    let rig = cook(path, model)?;
    if rig.cloths.is_empty() {
        let left = |name: &String| ClothFound::left(name, only_a_figure("its clips hold no pose"));
        return Ok(model.cloths.iter().map(left).collect());
    }
    rig.cloths
        .iter()
        .map(|cloth| ClothFound::new(cloth, &rig.names))
        .collect()
}

/// Cook the rig of the model at `path`, whose clips are `model.clips`.
pub(crate) fn cook(path: &Path, model: &Model) -> Result<Rig, CookError> {
    let (document, buffers) = crate::mesh::open(path)?;
    let layout = Layout::read(&document, &model.clips);
    let mut notes = Vec::new();
    let (joints, bound) = joints(&document, &buffers, &layout, &mut notes)?;
    let skeleton = Skeleton::encode(&joints);
    let rig = Skeleton::open(ProductBytes::copy_from(&skeleton))?;
    let binding = [*rig.binding().as_bytes()];
    let (skinned, became) = skin(
        &document, &buffers, model, &layout, &bound, &binding, &mut notes,
    )?;
    let lenders = borrowed::lenders(model, &document, &layout)?;
    let sampled = sampled(&document, &buffers, &layout, &lenders, &model.clips);
    let names = names(&document, &layout);
    let skin = Skin::open(ProductBytes::copy_from(&skinned))?;
    let gaits = figure(&names, &joints, skin.vertices(), model, &sampled);
    let figure = match &gaits {
        None => None,
        Some(Gaits {
            set,
            missing,
            notes: left,
            ..
        }) => {
            notes.extend(left.iter().cloned());
            let reason = missing.iter();
            notes.extend(reason.map(|reason| format!("a Figure cannot walk it: {reason}")));
            Some(crate::figure::encode(set)?)
        }
    };
    let clips = sampled
        .iter()
        .map(|(seconds, poses)| {
            let count = u32::try_from(joints.len()).unwrap_or(u32::MAX);
            ContainerWriter::new(CLIP_MAGIC)
                .section(*b"BIND", &binding)
                .section(*b"META", &[[count, seconds.to_bits(), 0]])
                .section(*b"POSE", poses)
                .finish()
        })
        .collect::<Vec<_>>();
    let moving = SkinnedProduct::with_clips(
        rig,
        skin,
        clips
            .iter()
            .map(|clip| Clip::open(ProductBytes::copy_from(clip)))
            .collect::<Result<_, _>>()?,
    )?;
    let parts: Vec<_> = became
        .runs
        .iter()
        .map(|run| {
            let name = document
                .nodes()
                .nth(run.node)
                .and_then(|node| cloth_name(&node));
            let name = crate::figure::title(name?);
            model.cloths.iter().position(|cloth| *cloth == name)
        })
        .collect();
    let mut cloths = Vec::new();
    if let Some(gaits) = &gaits {
        let wearer = crate::cloth::Wearer {
            skeleton: moving.skeleton(),
            skin: moving.skin(),
            names: &names,
            parts: &parts,
            gaits: &gaits.set,
            cannot: gaits.missing.as_deref(),
        };
        for (part, name) in model.cloths.iter().enumerate() {
            let cloth = wearer.cook(part, name)?;
            let left = cloth.left.iter();
            notes.extend(left.map(|why| format!("its cloth '{name}' follows the bones. {why}")));
            cloths.push(cloth);
        }
    }
    Ok(Rig {
        skeleton,
        skin: skinned,
        clips,
        figure,
        cloths,
        names,
        notes,
        became,
    })
}

/// Each clip's length and poses.
fn sampled(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    layout: &Layout,
    lenders: &[borrowed::Lender],
    clips: &[ClipName],
) -> Vec<(f32, Vec<JointTransform>)> {
    let tracks = |clip: &ClipName| tracks_of(document, buffers, layout, lenders, clip);
    let sampled = clips.iter().map(|clip| sample(&tracks(clip), layout));
    sampled.collect()
}

/// What moves in one clip, from the file that has it.
fn tracks_of(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    layout: &Layout,
    lenders: &[borrowed::Lender],
    clip: &ClipName,
) -> Vec<Track> {
    let lender = clip.from.and_then(|index| lenders.get(index));
    let from = lender.map_or(document, |lender| &lender.document);
    let Some(animation) = from.animations().nth(clip.animation) else {
        return Vec::new();
    };
    let own = |node: usize| layout.joint_of.get(&node).copied();
    lender.map_or_else(
        || tracks(&animation, buffers, own),
        |lender| lender.tracks(&animation),
    )
}

/// What a figure found in a model whose clips are named like one's.
pub(crate) struct Gaits {
    pub(crate) set: LocomotionParts,
    /// The speed of each clip that was chosen as a gait, in metres a second.
    paces: BTreeMap<String, f32>,
    /// Why the set only stands, when it does.
    pub(crate) missing: Option<String>,
    /// What each clip was chosen for, by its place in the model.
    pub(crate) uses: Vec<(usize, crate::figure::Use)>,
    /// How the feet of each clip slide by themselves.
    pub(crate) slides: BTreeMap<usize, crate::figure::step::Slide>,
    /// The clips it goes without, one sentence each.
    pub(crate) notes: Vec<String>,
    /// The joints' names.
    pub(crate) names: Vec<String>,
}

impl Gaits {
    /// The speed of the gait that the clip `name` is, in metres a second.
    pub(crate) fn pace(&self, name: &str) -> Option<f32> {
        self.paces.get(name).copied()
    }
}

/// The gaits of a model, or `None` when its clips are not named for an idle and a gait.
pub(crate) fn gaits(path: &Path, model: &Model) -> Result<Option<Gaits>, CookError> {
    if crate::figure::lacks(&model.clip_names(), model.figure.as_ref()).is_some() {
        return Ok(None);
    }
    Ok(posed(path, model)?.and_then(|posed| posed.gaits))
}

/// A model on its skeleton, and every pose of its clips.
pub(crate) struct Posed {
    pub(crate) skeleton: crate::locomotion::Skeleton,
    pub(crate) vertices: Vec<SkinVertex>,
    /// The length of each clip of the model and its poses, one skeleton after another.
    pub(crate) clips: Vec<(f32, Vec<JointTransform>)>,
    pub(crate) gaits: Option<Gaits>,
}

/// The model at `path` with its poses, or `None` when nothing in it moves by a joint.
pub(crate) fn posed(path: &Path, model: &Model) -> Result<Option<Posed>, CookError> {
    let (document, buffers) = crate::mesh::open(path)?;
    let layout = Layout::read(&document, &model.clips);
    if layout.meshes.is_empty() || !(1..MAX_JOINTS).contains(&layout.bones.len()) {
        return Ok(None);
    }
    let mut notes = Vec::new();
    let (joints, bound) = joints(&document, &buffers, &layout, &mut notes)?;
    let skeleton = Skeleton::open(ProductBytes::copy_from(&Skeleton::encode(&joints)))?;
    let binding = [*skeleton.binding().as_bytes()];
    let (skin, _) = skin(
        &document, &buffers, model, &layout, &bound, &binding, &mut notes,
    )?;
    let skin = Skin::open(ProductBytes::copy_from(&skin))?;
    let lenders = borrowed::lenders(model, &document, &layout)?;
    let clips = sampled(&document, &buffers, &layout, &lenders, &model.clips);
    let names = names(&document, &layout);
    let gaits = figure(&names, &joints, skin.vertices(), model, &clips);
    Ok(Some(Posed {
        skeleton: crate::locomotion::Skeleton { names, joints },
        vertices: skin.vertices().to_vec(),
        clips,
        gaits,
    }))
}

/// Each joint's name in the file, or one of its own where the file has none that can be kept.
fn names(document: &gltf::Gltf, layout: &Layout) -> Vec<String> {
    let nodes: Vec<_> = document.nodes().collect();
    let mut names = vec!["origin".to_owned()];
    for bone in &layout.bones {
        let name = nodes[bone.node].name().unwrap_or_default().trim();
        let own = !name.is_empty() && name.len() <= NAME_BYTES && !names.iter().any(|n| n == name);
        names.push(if own {
            name.to_owned()
        } else {
            format!("joint {}", names.len())
        });
    }
    names
}

fn figure(
    names: &[String],
    joints: &[Joint],
    vertices: &[SkinVertex],
    model: &Model,
    sampled: &[(f32, Vec<JointTransform>)],
) -> Option<Gaits> {
    use crate::figure::{Motion, Use, chosen, find, stances, standing, title};
    let clips = &model.clips;
    // A name that nobody has was refused as the model was read.
    let chosen = chosen(&model.clip_names(), model.figure.as_ref()).ok()??;
    let skeleton = crate::locomotion::Skeleton {
        names: names.to_vec(),
        joints: joints.to_vec(),
    };
    let motions: Vec<_> = clips
        .iter()
        .zip(sampled)
        .map(|(clip, (seconds, poses))| Motion {
            name: &clip.name,
            seconds: *seconds,
            poses,
        })
        .collect();
    let file = model.figure.as_ref();
    let stances = stances(&model.clip_names(), file);
    match find(&skeleton, vertices, &motions, (&chosen, &stances), file) {
        Ok(crate::figure::Found { set, slides, notes }) => {
            let pace = |&(clip, _): &(usize, Use)| {
                let name = &clips[clip].name;
                let own = title(name);
                let goes = |l: &&LoopRecord| l.role().goes() && !l.reversed();
                let mut gaits = set.loops.iter().filter(goes);
                let gait = gaits.find(|record| record.name() == own)?;
                Some((name.clone(), gait.own_speed()))
            };
            Some(Gaits {
                paces: chosen.iter().filter_map(pace).collect(),
                set,
                missing: None,
                uses: chosen,
                slides,
                notes,
                names: skeleton.names,
            })
        }
        Err(reason) => Some(Gaits {
            set: standing(&skeleton, &motions, &chosen).ok()?,
            paces: BTreeMap::new(),
            uses: chosen,
            slides: BTreeMap::new(),
            notes: Vec::new(),
            names: skeleton.names,
            missing: Some(match reason {
                // Its maker reads this, and never named a locomotion set.
                CookError::Source(why) => match why.strip_prefix("locomotion: ") {
                    Some(why) => why.to_owned(),
                    None => why,
                },
                other => other.to_string(),
            }),
        }),
    }
}

/// The skeleton in its bind pose.
struct Bound {
    /// Model space of each joint at rest.
    worlds: Vec<Mat4>,
    /// What moves each skin's vertices into the space the first skin of its joints was bound in.
    fits: BTreeMap<usize, Mat4>,
}

fn joints(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    layout: &Layout,
    notes: &mut Vec<String>,
) -> Result<(Vec<Joint>, Bound), CookError> {
    let mut binds = BTreeMap::<usize, Mat4>::new();
    let mut fits = BTreeMap::new();
    let nodes: Vec<_> = document.nodes().collect();
    for (node, ..) in &layout.meshes {
        let Some(skin) = nodes[*node].skin() else {
            continue;
        };
        if fits.contains_key(&skin.index()) {
            continue;
        }
        let matrices = inverse_binds(&skin, buffers)?;
        // Skins may bind the same joints from different places, as two meshes with different
        // origins do. The later one is moved to where the first was.
        let fit = skin
            .joints()
            .zip(&matrices)
            .find_map(|(joint, inverse)| Some(*binds.get(&joint.index())? * *inverse))
            .unwrap_or(Mat4::IDENTITY);
        for (joint, inverse) in skin.joints().zip(&matrices) {
            let bind = fit * inverse.inverse();
            let known = binds.entry(joint.index()).or_insert(bind);
            if !known.abs_diff_eq(bind, SKEW * known.w_axis.length().max(1.0)) {
                notes.push(format!(
                    "two skins bind the joint {} differently; the second may look bent. Bind both \
                     in one pose and export again",
                    label(&joint)
                ));
            }
        }
        fits.insert(skin.index(), fit);
    }
    let origin = Joint {
        identity: *ContentHash::of(b"origin").as_bytes(),
        parent: ROOT_PARENT,
        rest: JointTransform::IDENTITY,
        inverse_bind: Mat4::IDENTITY.to_cols_array_2d(),
    };
    let mut joints = vec![origin];
    let mut worlds = vec![Mat4::IDENTITY];
    for (index, bone) in layout.bones.iter().enumerate() {
        let above = worlds[bone.parent];
        let mut rest = bone.transform(bone.still, layout.parity(bone.parent));
        let bind = binds
            .get(&bone.node)
            .filter(|bind| bind.is_finite())
            .map(|bind| *bind * Mat4::from_scale(Vec3::splat(bone.parity)));
        if let Some(bind) = bind {
            let (scale, rotation, translation) =
                (above.inverse() * bind).to_scale_rotation_translation();
            if scale.is_finite() && rotation.is_finite() && translation.is_finite() {
                rest = JointTransform {
                    translation: translation.to_array(),
                    rotation: unit(rotation).to_array(),
                    scale: scale.abs().max(Vec3::splat(LEAST_SCALE)).to_array(),
                };
            }
        }
        let world = above * rest.matrix();
        if let Some(bind) = bind
            && !(world * bind.inverse()).abs_diff_eq(Mat4::IDENTITY, SKEW)
        {
            notes.push(format!(
                "the joint {} is bound skewed or mirrored, which Thrum cannot pose; it may look \
                 bent. Apply the armature's scale and export again",
                label(&nodes[bone.node])
            ));
        }
        joints.push(Joint {
            identity: *ContentHash::of(format!("{index} {}", bone.node).as_bytes()).as_bytes(),
            parent: u32::try_from(bone.parent).unwrap_or(u32::MAX),
            rest,
            inverse_bind: world.inverse().to_cols_array_2d(),
        });
        worlds.push(world);
    }
    Ok((joints, Bound { worlds, fits }))
}

fn label(node: &gltf::Node<'_>) -> String {
    node.name()
        .map_or_else(|| node.index().to_string(), |name| format!("'{name}'"))
}

fn inverse_binds(
    skin: &gltf::Skin<'_>,
    buffers: &[gltf::buffer::Data],
) -> Result<Vec<Mat4>, CookError> {
    let count = skin.joints().len();
    let reader = skin.reader(|buffer| buffers.get(buffer.index()).map(|data| &data.0[..]));
    let matrices: Vec<Mat4> = reader.read_inverse_bind_matrices().map_or_else(
        || vec![Mat4::IDENTITY; count],
        |matrices| {
            matrices
                .map(|matrix| Mat4::from_cols_array_2d(&matrix))
                .collect()
        },
    );
    if matrices.len() < count || matrices.iter().any(|matrix| !matrix.is_finite()) {
        return Err(CookError::Source(
            "a glTF skin has too few or broken inverse bind matrices".into(),
        ));
    }
    Ok(matrices)
}

/// Every set of joints and weights of a primitive, one list for each vertex.
fn weights(
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
    vertices: usize,
) -> Vec<Vec<(usize, f32)>> {
    let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| &data.0[..]));
    let mut followed = vec![Vec::new(); vertices];
    for set in 0.. {
        let (Some(joints), Some(weights)) = (reader.read_joints(set), reader.read_weights(set))
        else {
            break;
        };
        for ((vertex, joints), weights) in followed
            .iter_mut()
            .zip(joints.into_u16())
            .zip(weights.into_f32())
        {
            let pairs = joints.map(usize::from).into_iter().zip(weights);
            vertex.extend(pairs.filter(|&(_, weight)| weight.is_finite() && weight > 0.0));
        }
    }
    followed
}

/// How each vertex of a skinned primitive is moved while the scene is at rest, or `None` when
/// `node` has no skin.
pub(crate) fn at_rest(
    document: &gltf::Gltf,
    node: &gltf::Node<'_>,
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
    vertices: usize,
) -> Result<Option<Vec<Mat4>>, CookError> {
    let Some(skin) = node.skin() else {
        return Ok(None);
    };
    let mut worlds = BTreeMap::new();
    let mut open: Vec<_> = scene_nodes(document)
        .map(|node| (node, Mat4::IDENTITY))
        .collect();
    while let Some((node, above)) = open.pop() {
        let world = above * Mat4::from_cols_array_2d(&node.transform().matrix());
        worlds.insert(node.index(), world);
        open.extend(node.children().map(|child| (child, world)));
    }
    let palette: Vec<Mat4> = skin
        .joints()
        .zip(inverse_binds(&skin, buffers)?)
        .map(|(joint, inverse)| {
            let world = worlds.get(&joint.index()).copied();
            world.unwrap_or(Mat4::IDENTITY) * inverse
        })
        .collect();
    let blend = |followed: Vec<(usize, f32)>| {
        let total: f32 = followed.iter().map(|(_, weight)| weight).sum();
        let mut blended = Mat4::ZERO;
        for (joint, weight) in followed {
            blended += palette.get(joint).copied().unwrap_or(Mat4::IDENTITY) * (weight / total);
        }
        if total > 0.0 {
            blended
        } else {
            palette.first().copied().unwrap_or(Mat4::IDENTITY)
        }
    };
    Ok(Some(
        weights(primitive, buffers, vertices)
            .into_iter()
            .map(blend)
            .collect(),
    ))
}

/// One corner while the skin is welded: what it stores, and where its own material's maps are read.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Corner {
    vertex: SkinVertex,
    material_uv: [f32; 2],
}

/// The skin's product, whose submeshes are the runs of what the file's vertices became.
fn skin(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    model: &Model,
    layout: &Layout,
    bound: &Bound,
    binding: &[[u8; 32]; 1],
    notes: &mut Vec<String>,
) -> Result<(Vec<u8>, Became<SkinVertex>), CookError> {
    let nodes: Vec<_> = document.nodes().collect();
    let palette = bound.worlds.len();
    let mut report = AnimationCookReport::default();
    let mut corners = Vec::<Corner>::new();
    let mut indices = Vec::<u32>::new();
    let mut submeshes = Vec::new();
    let mut worn = Vec::new();
    let mut runs = Vec::new();
    for &(node, joint, offset) in &layout.meshes {
        let node = &nodes[node];
        let skin = node.skin();
        let slots: Vec<u32> = skin
            .iter()
            .flat_map(gltf::Skin::joints)
            .map(|slot| layout.joint_of.get(&slot.index()).copied().unwrap_or(0))
            .filter_map(|joint| u32::try_from(joint).ok())
            .collect();
        // Where the vertices are while the skeleton rests, and whether that mirrors them.
        let (place, mirrored) = if let Some(skin) = &skin {
            let fit = bound.fits.get(&skin.index()).copied();
            let fit = fit.unwrap_or(Mat4::IDENTITY);
            (fit, fit.determinant() < 0.0)
        } else {
            let mirror = Mat4::from_scale(Vec3::splat(layout.parity(joint)));
            let hung = mirror * offset;
            (bound.worlds[joint] * hung, hung.determinant() < 0.0)
        };
        let normals_by = crate::mesh::normal_matrix(Mat3::from_mat4(place));
        let own = u32::try_from(joint).unwrap_or(0);
        for primitive in node
            .mesh()
            .iter()
            .flat_map(gltf::Mesh::primitives)
            .filter(|primitive| primitive.mode() == gltf::mesh::Mode::Triangles)
        {
            let Some(part) = crate::mesh::Part::read(&primitive, buffers, model)? else {
                continue;
            };
            let mut followed = if skin.is_some() {
                weights(&primitive, buffers, part.positions.len())
            } else {
                vec![Vec::new(); part.positions.len()]
            };
            let base = u32::try_from(corners.len()).unwrap_or(u32::MAX);
            for (index, position) in part.positions.iter().enumerate() {
                let pairs = std::mem::take(&mut followed[index]);
                let (mut joints, shares): (Vec<u32>, Vec<f32>) = pairs
                    .into_iter()
                    .filter_map(|(slot, weight)| Some((*slots.get(slot)?, weight)))
                    .unzip();
                let shares = if joints.is_empty() {
                    joints.push(slots.first().copied().unwrap_or(own));
                    vec![1.0]
                } else {
                    shares
                };
                let (joints, weights) = influences(&joints, &shares, palette, &mut report)
                    .map_err(|reason| CookError::Source(format!("glTF skin: {reason}")))?;
                let normal = normals_by * Vec3::from(part.normals[index]);
                let vertex = SkinVertex {
                    position: place.transform_point3(Vec3::from(*position)).to_array(),
                    normal: normal.normalize_or(Vec3::Y).to_array(),
                    uv: part.uvs[index],
                    joints,
                    weights,
                };
                corners.push(Corner {
                    vertex,
                    material_uv: part.material_uvs[index],
                });
            }
            let start = indices.len();
            for &[a, b, c] in part.indices.as_chunks::<3>().0 {
                let triangle = if mirrored { [a, c, b] } else { [a, b, c] };
                indices.extend(triangle.map(|corner| corner + base));
            }
            submeshes.push(Submesh {
                index_offset: u32::try_from(start).unwrap_or(u32::MAX),
                index_count: u32::try_from(indices.len() - start).unwrap_or(u32::MAX),
                ..Submesh::default()
            });
            worn.push(part.material);
            runs.push(Run {
                node: node.index(),
                primitive: primitive.index(),
                count: part.positions.len(),
            });
        }
    }
    if report.max_dropped_skin_weight > 0.05 {
        notes.push(
            "some of its vertices follow more than four joints; Thrum keeps the four strongest"
                .into(),
        );
    }
    let (unique, remap) = meshopt::generate_vertex_remap(&corners, Some(&indices));
    let whole = std::mem::take(&mut corners);
    let mut corners = meshopt::remap_vertex_buffer(&whole, unique, &remap);
    let mut indices = meshopt::remap_index_buffer(Some(&indices), unique, &remap);
    for part in &submeshes {
        let range = part.index_offset as usize..(part.index_offset + part.index_count) as usize;
        meshopt::optimize_vertex_cache_in_place(&mut indices[range], corners.len());
    }
    let whole = whole.iter().map(|corner| corner.vertex);
    let became = Became::follow(runs, whole, (unique, &remap), &indices);
    meshopt::optimize_vertex_fetch_in_place(&mut indices, &mut corners);
    let vertices: Vec<_> = corners.iter().map(|corner| corner.vertex).collect();
    let material_uvs = crate::material::stored_uvs(
        vertices.iter().map(|vertex| vertex.uv),
        corners.iter().map(|corner| corner.material_uv).collect(),
    );
    let bytes = ContainerWriter::new(SKIN_MAGIC)
        .section(*b"BIND", binding)
        .section(*b"VERT", &vertices)
        .section(*b"INDX", &indices)
        .section(mesh_tag::SUBMESHES, &submeshes)
        .materials(model.table(worn)?.as_ref(), &material_uvs)
        .finish();
    Ok((bytes, became))
}

/// One channel's keys.
struct Track {
    joint: usize,
    times: Vec<f32>,
    keys: Keys,
    how: gltf::animation::Interpolation,
}

enum Keys {
    Move(Vec<Vec3>),
    Turn(Vec<Quat>),
    Stretch(Vec<Vec3>),
}

/// How long each clip of `model` plays.
pub(crate) fn seconds(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    model: &Model,
) -> Result<Vec<f32>, CookError> {
    if model.clips.is_empty() {
        return Ok(Vec::new());
    }
    let layout = Layout::read(document, &model.clips);
    let lenders = borrowed::lenders(model, document, &layout)?;
    let tracks = |clip| tracks_of(document, buffers, &layout, &lenders, clip);
    let clips = model.clips.iter();
    Ok(clips.map(|clip| span(&tracks(clip)).1).collect())
}

/// When a clip starts, how long it lasts and how many steps it is sampled in. A clip of one
/// moment is a pose, held for one sample.
fn span(tracks: &[Track]) -> (f32, f32, usize) {
    let all = || tracks.iter().flat_map(|track| &track.times).copied();
    let start = all().fold(f32::INFINITY, f32::min);
    let length = all().fold(f32::NEG_INFINITY, f32::max) - start;
    if length.is_finite() && length > 0.0 {
        (start, length, steps(length))
    } else {
        (0.0, 1.0 / SAMPLE_RATE, 0)
    }
}

fn tracks(
    animation: &gltf::Animation<'_>,
    buffers: &[gltf::buffer::Data],
    joint_of: impl Fn(usize) -> Option<usize>,
) -> Vec<Track> {
    use gltf::animation::util::ReadOutputs;
    let mut tracks = Vec::new();
    for channel in animation.channels() {
        let Some(joint) = joint_of(channel.target().node().index()) else {
            continue;
        };
        let reader = channel.reader(|buffer| buffers.get(buffer.index()).map(|data| &data.0[..]));
        let (Some(times), Some(outputs)) = (reader.read_inputs(), reader.read_outputs()) else {
            continue;
        };
        let keys = match outputs {
            ReadOutputs::Translations(keys) => Keys::Move(keys.map(Vec3::from).collect()),
            ReadOutputs::Rotations(keys) => {
                Keys::Turn(keys.into_f32().map(Quat::from_array).collect())
            }
            ReadOutputs::Scales(keys) => Keys::Stretch(keys.map(Vec3::from).collect()),
            ReadOutputs::MorphTargetWeights(_) => continue,
        };
        let times: Vec<f32> = times.collect();
        if !times.is_empty() && times.iter().all(|time| time.is_finite()) {
            tracks.push(Track {
                joint,
                times,
                keys,
                how: channel.sampler().interpolation(),
            });
        }
    }
    tracks
}

/// How long a clip lasts and its poses, joints in palette order.
fn sample(tracks: &[Track], layout: &Layout) -> (f32, Vec<JointTransform>) {
    let (start, seconds, steps) = span(tracks);
    let mut poses = Vec::with_capacity((steps + 1) * (layout.bones.len() + 1));
    for step in 0..=steps {
        let at = start + seconds * step as f32 / steps.max(1) as f32;
        poses.extend(pose_at(tracks, layout, at));
    }
    (seconds, poses)
}

/// The joints in palette order at a moment of the file, by its own keys.
fn pose_at(tracks: &[Track], layout: &Layout, at: f32) -> impl Iterator<Item = JointTransform> {
    let mut locals: Vec<Local> = layout.bones.iter().map(|bone| bone.still).collect();
    for track in tracks {
        track.apply(at, &mut locals[track.joint - 1]);
    }
    let bones = layout.bones.iter().zip(locals);
    let moved = bones.map(|(bone, local)| bone.transform(local, layout.parity(bone.parent)));
    std::iter::once(JointTransform::IDENTITY).chain(moved)
}

/// Even steps across a span of this many seconds.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the span is positive and an hour of samples fits"
)]
fn steps(span: f32) -> usize {
    ((span.min(3_600.0) * SAMPLE_RATE).ceil() as usize).max(1)
}

impl Track {
    fn apply(&self, at: f32, local: &mut Local) {
        let next = self.times.partition_point(|time| *time <= at);
        let from = next.saturating_sub(1);
        let to = next.min(self.times.len() - 1);
        let gap = self.times[to] - self.times[from];
        let along = if gap > 0.0 {
            ((at - self.times[from]) / gap).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let span = Span {
            from,
            to,
            gap,
            along,
            how: self.how,
        };
        match &self.keys {
            Keys::Move(keys) => local.0 = span.vector(keys).unwrap_or(local.0),
            Keys::Stretch(keys) => local.2 = span.vector(keys).unwrap_or(local.2),
            Keys::Turn(keys) => local.1 = span.turn(keys).unwrap_or(local.1),
        }
    }
}

/// The two keys around a moment.
struct Span {
    from: usize,
    to: usize,
    gap: f32,
    along: f32,
    how: gltf::animation::Interpolation,
}

impl Span {
    fn vector(&self, keys: &[Vec3]) -> Option<Vec3> {
        use gltf::animation::Interpolation::{CubicSpline, Linear, Step};
        let value = match self.how {
            Step => *keys.get(self.from)?,
            Linear => keys.get(self.from)?.lerp(*keys.get(self.to)?, self.along),
            CubicSpline => {
                let [a, leaving, arriving, b] = self.spline();
                let key = |key: usize, part: usize| keys.get(key * 3 + part).copied();
                key(self.from, 1)? * a
                    + key(self.from, 2)? * leaving
                    + key(self.to, 0)? * arriving
                    + key(self.to, 1)? * b
            }
        };
        value.is_finite().then_some(value)
    }

    fn turn(&self, keys: &[Quat]) -> Option<Quat> {
        use gltf::animation::Interpolation::{CubicSpline, Linear, Step};
        Some(match self.how {
            Step => unit(*keys.get(self.from)?),
            Linear => unit(*keys.get(self.from)?).slerp(unit(*keys.get(self.to)?), self.along),
            CubicSpline => {
                let [a, leaving, arriving, b] = self.spline();
                let key = |key: usize, part: usize| keys.get(key * 3 + part).copied();
                unit(
                    key(self.from, 1)? * a
                        + key(self.from, 2)? * leaving
                        + key(self.to, 0)? * arriving
                        + key(self.to, 1)? * b,
                )
            }
        })
    }

    /// Hermite weights of the first value, its tangent, the second value's tangent and it.
    fn spline(&self) -> [f32; 4] {
        let t = self.along;
        let (square, cube) = (t * t, t * t * t);
        [
            2.0 * cube - 3.0 * square + 1.0,
            (cube - 2.0 * square + t) * self.gap,
            (cube - square) * self.gap,
            3.0 * square - 2.0 * cube,
        ]
    }
}

#[cfg(test)]
mod tests;
