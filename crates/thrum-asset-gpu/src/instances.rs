//! Models placed afresh for every picture: any number of copies, each with its own place, look
//! and pose, in one draw for each part of a model.
//!
//! A [`MeshPlacement`] stands where its configuration put it. [`ModelInstances`] is a list that
//! the owner of the scene replaces whenever it likes, and the next frame shows exactly that list.
//! The models themselves load, stream and reload with the rest of the cooked publication.
//!
//! Nothing outside [`ModelInstances::new`] names the code that draws the list, so a program that
//! never makes one links none of it.

use std::sync::{Arc, Mutex, PoisonError};

use thrum_render::contribution::{
    CasterChanges, ContributionFrame, RayInstances, SceneSurface, SecondaryShadowCascade,
    SecondaryViewFrame, ShadowBounds,
};

use crate::load::ResidentSet;
use crate::{MeshPlacement, SkinnedPlacement};

mod draw;

/// One model that instances may show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstancedModel {
    /// Manifest name of the model, as [`MeshPlacement::model`] takes it.
    pub name: String,
    /// The names of its clips. A model without any stands still.
    pub clips: Vec<String>,
    /// Whether it was cooked with gaits, which [`ModelInstances::gaits`] then gives.
    pub walks: bool,
    /// The names of its cloths, which [`ModelInstances::garments`] then gives.
    pub cloths: Vec<String>,
}

/// One copy of a model in the next picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelInstance {
    /// Index into the models the list was made with.
    pub model: usize,
    /// What this copy is from one picture to the next. No two copies in a list share a key.
    pub key: u64,
    /// Changes when the copy with this key jumps or is a new thing: it then has no motion.
    pub life: u64,
    /// Column-major object-to-world transform. Each axis may have its own scale.
    pub transform: [[f32; 4]; 4],
    /// What it wears.
    pub look: InstanceLook,
    /// The pose of a model with clips, or `None` as it rests.
    pub pose: Option<InstancePose>,
    /// The basis its surfaces are lit as if they had, in place of the transform's own: for a copy
    /// squeezed towards the eye, whose faces keep the way they look.
    pub normals: Option<[[f32; 3]; 3]>,
    /// Whether it casts shadows and other surfaces' rays meet it. One drawn in front of the eye
    /// does not: it is not where it seems to be.
    pub casts_shadows: bool,
    /// Whether it is somebody who carries a lamp, or is worn or held by them. The lamp they stand round
    /// ([`Carrier`](thrum_render::synthetic::Carrier)) shines through it.
    pub of_carrier: bool,
}

/// What one copy of a model wears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InstanceLook {
    /// The model's own materials, their colours multiplied by a linear tint.
    Own([f32; 3]),
    /// One plain material over the whole model, which keeps its relief and its cut-outs.
    Painted {
        /// Linear colour.
        colour: [f32; 3],
        /// Roughness, 0–1.
        roughness: f32,
        /// Metalness, 0–1.
        metalness: f32,
        /// Linear light it gives off, where one is the luminance shown as white.
        glow: [f32; 3],
    },
}

/// A moment of one clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanceClip {
    /// Index into the model's clips.
    pub clip: usize,
    /// Seconds since the clip began. A looping clip comes round again; another holds its end.
    pub seconds: f32,
    /// Whether the clip starts again at its end.
    pub looping: bool,
}

/// The pose of one copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InstancePose {
    /// The model's own clips play.
    Clips(InstanceClips),
    /// Whoever wrote the list posed it.
    Joints {
        /// The place of its first joint among the joints given with the list. They are in the
        /// skeleton's order, in the model's space.
        first: usize,
        /// How far it goes from the model's origin, where that is further than its clips take it:
        /// somebody who lies, or a cloak that flies.
        reach: f32,
        /// Whether its cloths swing. After its joints come its cloths' points then, those of each
        /// full net in order, as what takes the skin round a point from where it was bound to its
        /// place in the model's space. Otherwise they hang on its joints.
        worn: bool,
    },
}

/// A clip, and the clip it blends out of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanceClips {
    /// The clip that plays.
    pub to: InstanceClip,
    /// The clip before it, while the two blend.
    pub from: Option<InstanceClip>,
    /// How much of `to` shows, 0–1.
    pub blend: f32,
}

/// What the last submitted frame drew from a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstanceStats {
    /// Copies in the list whose model is resident.
    pub shown: usize,
    /// Copies the main camera could see.
    pub in_view: usize,
    /// Draw calls of the main camera's shaded pass.
    pub main_draws: usize,
    /// Draw calls of every pass.
    pub draws: usize,
    /// Distinct poses sampled.
    pub poses: usize,
}

/// The copies of one picture and the joints of those posed by hand.
#[derive(Default)]
struct Picture {
    copies: Vec<ModelInstance>,
    joints: Vec<[[f32; 4]; 4]>,
}

pub(crate) struct Shared {
    list: Mutex<Arc<Picture>>,
    stats: Mutex<InstanceStats>,
    /// The models to hold, by index, in order.
    kept: Mutex<Arc<[usize]>>,
    /// The models a submitted frame holds, or `None` before the first.
    resident: Mutex<Option<Arc<[usize]>>>,
    /// The models whose last preparation failed.
    refused: Mutex<Option<Arc<[usize]>>>,
    /// What each model in the resident set was cooked with, for whoever poses its copies.
    lent: Mutex<Vec<Lent>>,
}

/// A model without its skeleton as the device holds it, and the materials of its parts.
pub(crate) type Still = (Arc<crate::load::GpuMesh>, crate::load::ResidentModel);

/// One resident model, and its gaits and cloths, admitted for its skeleton and its skin.
#[derive(Clone, Default)]
struct Lent {
    still: Option<Still>,
    gaits: Option<Arc<thrum_animation::Locomotion>>,
    garments: Vec<Arc<thrum_animation::cloth::Garment>>,
    clips: Vec<Arc<thrum_asset::animation::Clip>>,
}

type Open = fn(&SceneSurface<'_>, &crate::material::Target) -> Box<dyn Stage>;

/// The list of models one scene shows. Clones share it: keep one to write and give the other to
/// [`crate::CookedConfig::instances`].
#[derive(Clone)]
pub struct ModelInstances {
    models: Arc<[InstancedModel]>,
    shared: Arc<Shared>,
    open: Open,
}

impl std::fmt::Debug for ModelInstances {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelInstances")
            .field("models", &self.models)
            .finish_non_exhaustive()
    }
}

impl ModelInstances {
    /// An empty list of copies of `models`.
    ///
    /// ```
    /// use thrum_asset_gpu::{CookedConfig, InstancedModel, ModelInstances};
    ///
    /// let props = ModelInstances::new(vec![InstancedModel {
    ///     name: "props/crate".into(),
    ///     clips: Vec::new(),
    ///     walks: false,
    ///     cloths: Vec::new(),
    /// }]);
    /// let mut config = CookedConfig::new(std::path::PathBuf::from("store"), Vec::new());
    /// config.instances = Some(props.clone());
    /// props.show(Vec::new());
    /// ```
    #[must_use]
    pub fn new(models: Vec<InstancedModel>) -> Self {
        let all = (0..models.len()).collect();
        Self {
            models: models.into(),
            shared: Arc::new(Shared {
                list: Mutex::default(),
                stats: Mutex::default(),
                kept: Mutex::new(all),
                resident: Mutex::default(),
                refused: Mutex::default(),
                lent: Mutex::default(),
            }),
            open: draw::open,
        }
    }

    /// The models a [`ModelInstance::model`] indexes.
    #[must_use]
    pub fn models(&self) -> &[InstancedModel] {
        &self.models
    }

    /// Hold these models, by index, and give back the memory of the others. A new list holds all
    /// of its models. The models that are wanted and not here load behind the running scene, and
    /// the ones that are here stay while they do.
    pub fn keep(&self, models: impl IntoIterator<Item = usize>) {
        let kept: std::collections::BTreeSet<_> = models
            .into_iter()
            .filter(|model| *model < self.models.len())
            .collect();
        *self
            .shared
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = kept.into_iter().collect();
    }

    pub(crate) fn kept(&self) -> Arc<[usize]> {
        let kept = self.shared.kept.lock();
        Arc::clone(&kept.unwrap_or_else(PoisonError::into_inner))
    }

    /// The models held by the frames submitted now, by index, in order. `None` until the first
    /// publication is drawn on this device.
    #[must_use]
    pub fn resident(&self) -> Option<Arc<[usize]>> {
        let resident = self.shared.resident.lock();
        resident.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Whether the store refused the models that are wanted now. [`crate::CookedStats::errors`]
    /// says why, and a newer publication may mend it.
    #[must_use]
    pub fn stuck(&self) -> bool {
        let refused = self.shared.refused.lock();
        let refused = refused.unwrap_or_else(PoisonError::into_inner);
        refused
            .as_ref()
            .is_some_and(|models| *models == self.kept())
    }

    pub(crate) fn refuse(&self, models: Option<Arc<[usize]>>) {
        *self
            .shared
            .refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = models;
    }

    pub(crate) fn landed(&self, models: Option<Arc<[usize]>>) {
        *self
            .shared
            .resident
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = models;
    }

    /// Show exactly these copies from the next frame on. The list that was shown is returned
    /// empty when nothing holds it any more, to be filled again.
    pub fn show(&self, list: Vec<ModelInstance>) -> Vec<ModelInstance> {
        self.show_posed(list, Vec::new()).0
    }

    /// [`Self::show`], with the joints that [`InstancePose::Joints`] counts from: each a
    /// column-major transform from the joint to the model.
    pub fn show_posed(
        &self,
        copies: Vec<ModelInstance>,
        joints: Vec<[[f32; 4]; 4]>,
    ) -> (Vec<ModelInstance>, Vec<[[f32; 4]; 4]>) {
        let mut shown = self
            .shared
            .list
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let old = std::mem::replace(&mut *shown, Arc::new(Picture { copies, joints }));
        let Picture {
            mut copies,
            mut joints,
        } = Arc::try_unwrap(old).unwrap_or_default();
        copies.clear();
        joints.clear();
        (copies, joints)
    }

    /// The gaits `model` was cooked with, once it is resident. A model saved again brings new
    /// ones, for the skeleton that is then drawn.
    #[must_use]
    pub fn gaits(&self, model: usize) -> Option<Arc<thrum_animation::Locomotion>> {
        self.lent(model)?.gaits
    }

    /// The cloths `model` was cooked with, as [`Self::gaits`] gives its gaits.
    #[must_use]
    pub fn garments(&self, model: usize) -> Vec<Arc<thrum_animation::cloth::Garment>> {
        self.lent(model).map_or_default(|lent| lent.garments)
    }

    /// `model` as it stands at rest, once it is resident. One saved again is another.
    pub(crate) fn still(&self, model: usize) -> Option<Still> {
        self.lent(model)?.still
    }

    /// Whether these are clones of one list.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    /// The clips of `model` in the order of [`InstancedModel::clips`], as [`Self::gaits`] gives its
    /// gaits.
    #[must_use]
    pub fn clips(&self, model: usize) -> Vec<Arc<thrum_asset::animation::Clip>> {
        self.lent(model).map_or_default(|lent| lent.clips)
    }

    fn lent(&self, model: usize) -> Option<Lent> {
        let lent = self.shared.lent.lock();
        let lent = lent.unwrap_or_else(PoisonError::into_inner);
        lent.get(model).cloned()
    }

    /// What the last submitted frame drew.
    #[must_use]
    pub fn stats(&self) -> InstanceStats {
        *self
            .shared
            .stats
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The placements that make the models resident, still ones and then moving ones.
    pub(crate) fn residents(&self) -> (Vec<MeshPlacement>, Vec<SkinnedPlacement>) {
        let still = |name: String| {
            let mut model = MeshPlacement::model(name);
            model.instanced = true;
            model
        };
        let meshes = self.models.iter().map(|model| still(model.name.clone()));
        let skins = self.moving().map(|(_, model)| {
            let name = &model.name;
            let mut clips = model.clips.iter().map(|clip| format!("{name}#clip.{clip}"));
            let first = clips.next().unwrap_or_default();
            let mut skin = SkinnedPlacement::new(
                still(format!("{name}#skin")),
                format!("{name}#skeleton"),
                first,
            )
            .with_clips(clips);
            skin.gaits = model.walks.then(|| format!("{name}#figure"));
            let cloths = model.cloths.iter();
            skin.cloths = cloths
                .map(|cloth| format!("{name}#cloth.{cloth}"))
                .collect();
            skin
        });
        (meshes.collect(), skins.collect())
    }

    /// The models with clips, in the order of their skins.
    pub(crate) fn moving(&self) -> impl Iterator<Item = (usize, &InstancedModel)> {
        self.models
            .iter()
            .enumerate()
            .filter(|(_, model)| !model.clips.is_empty())
    }

    pub(crate) fn stage(
        &self,
        surface: &SceneSurface<'_>,
        target: &crate::material::Target,
    ) -> Box<dyn Stage> {
        (self.open)(surface, target)
    }
}

/// The pipelines that draw a list on one scene surface.
pub(crate) trait Stage: wgpu::WasmNotSend {
    /// Bind a resident set whose instanced meshes and skins start at these indices.
    fn bind(
        &self,
        draw: &crate::draw::Pipelines,
        set: &ResidentSet,
        list: &ModelInstances,
    ) -> Box<dyn BoundInstances>;
}

/// Which camera a shaded pass draws for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Camera {
    Main { dry: bool },
    Receiver,
    Secondary(usize),
}

/// The system of a [`Thing::Piece`](thrum_render::pick::Thing::Piece) that is a model copy. Its key
/// is the copy's own, and its part is the model's.
pub const COPIES: &str = "model copies";

/// A list bound to the models of one resident set.
pub(crate) trait BoundInstances: wgpu::WasmNotSend {
    /// Take the list as it stands and stage what this frame reads of it.
    fn upload(
        &self,
        draw: &crate::draw::Pipelines,
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
    );
    fn draw(&self, camera: Camera, pass: &mut wgpu::RenderPass<'_>);
    /// Draw each part of each copy that the main camera sees and that may be on the pixel.
    fn draw_picked(&self, dry: bool, picked: &mut thrum_render::pick::PickPass<'_, '_>);
    /// The box that a copy fills in the last frame.
    fn copy_bounds(&self, key: u64) -> Option<ShadowBounds>;
    /// Draw the casters of the main scene or of secondary view `index`, and count the draws.
    fn draw_shadow(
        &self,
        index: Option<usize>,
        cascade: Option<&SecondaryShadowCascade>,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> usize;
    fn shadow_bounds(&self) -> Option<ShadowBounds>;
    /// Add the boxes of the copies that shade lamps and that no ray meets.
    fn casters_beyond_rays(&self, boxes: &mut Vec<ShadowBounds>);
    /// Say which copies do not cast where the last submitted frame had them.
    fn caster_changes(&self, changes: &mut CasterChanges);
    fn ray_instances(&self, instances: &mut RayInstances<'_>);
    fn submitted(&self, history_advanced: bool);
}
