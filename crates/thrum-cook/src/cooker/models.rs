//! Planning a glTF model: its geometry waits on its buffers, and each of its maps is a texture job.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thrum_asset::{ContentHash, ProductKind, Profile};

use super::identity::action_key;
use super::{Cooker, Job, ModelJob, ModelPart, Round};
use crate::CookError;
use crate::document::guarded;
use crate::material::{Map, Model};

/// The name of the model whose rig or map is published as `name`.
pub(super) fn plain_name(name: &str) -> String {
    name.split('#').next().unwrap_or(name).to_owned()
}

impl Cooker {
    /// The model at `path`, whose bytes have `hash`, without the maps whose images are missing.
    /// Its buffers are added to `inputs`.
    pub(super) fn model(
        &mut self,
        path: &Path,
        hash: ContentHash,
        files: &BTreeMap<PathBuf, ContentHash>,
        inputs: &mut Vec<(PathBuf, ContentHash)>,
    ) -> Result<Arc<Model>, CookError> {
        // What the model borrows and is told is read with it.
        let mut read = Vec::new();
        read.extend_from_slice(hash.as_bytes());
        let told = crate::figure::file::path(path);
        if let Some(hash) = files.get(&told) {
            read.extend_from_slice(hash.as_bytes());
            let root = &self.config.source;
            for motion in crate::figure::file::motions(root, std::iter::once(&*told)) {
                let hash = files.get(&motion).map(ContentHash::as_bytes);
                read.extend_from_slice(hash.unwrap_or(&[0; 32]));
            }
        }
        let key = (path.to_path_buf(), ContentHash::of(&read));
        let model = if let Some(model) = self.models.get(&key) {
            Arc::clone(model)
        } else {
            let root = &self.config.source;
            let bytes = crate::fs::read(root.join(path))?;
            if ContentHash::of(&bytes) != hash {
                return Err(CookError::SourceChanged);
            }
            let model = Arc::new(guarded(|| Model::read(root, path, &bytes))?);
            // Only the file's current version is asked for again.
            self.models.retain(|(known, _), _| known != path);
            self.models.insert(key, Arc::clone(&model));
            model
        };
        for buffer in &model.buffers {
            let hash = files.get(buffer).ok_or_else(|| {
                CookError::Source(format!("missing glTF buffer {}", buffer.display()))
            })?;
            inputs.push((buffer.clone(), *hash));
        }
        if model
            .maps
            .iter()
            .flat_map(Map::files)
            .all(|file| files.contains_key(file))
        {
            return Ok(model);
        }
        Ok(Arc::new(model.without(|map| {
            let file = map.files().find(|file| !files.contains_key(*file))?;
            Some(format!("its image {} is missing", file.display()))
        })))
    }

    /// Fit each `geometry` job to the maps `round` settled, so that no published model names a map
    /// its publication lacks: one that would keep every other model from drawing too.
    ///
    /// A map that failed keeps its last good product and stays a failure. One that never had a
    /// product is left out of the model and becomes a note. When the next sweep may mend it, the
    /// model waits for that instead.
    pub(super) fn settle_maps(&self, geometry: Vec<Job>, round: &mut Round) -> Vec<Job> {
        // Every product of a head shares its model, and its maps are named after the skin.
        let mut settled = HashMap::<PathBuf, Result<Arc<Model>, String>>::new();
        for job in &geometry {
            let Some(ModelJob {
                model,
                part: ModelPart::Geometry | ModelPart::Piece(_),
            }) = &job.model
            else {
                continue;
            };
            if !matches!(job.kind, ProductKind::Mesh | ProductKind::Skin) {
                continue;
            }
            let owner = job.owner();
            let lost = self.lost_maps(owner, model, round);
            if lost.is_empty() {
                continue;
            }
            let waits = lost
                .iter()
                .find(|(name, _)| round.unsettled.contains(&format!("{owner}{name}")));
            let outcome = if let Some((name, reason)) = waits {
                Err(format!("its map {name} is not ready: {reason}"))
            } else {
                round.failed.retain(|(name, _)| {
                    !name
                        .strip_prefix(owner)
                        .is_some_and(|map| lost.contains_key(map))
                });
                Ok(Arc::new(model.without(|map| lost.get(&map.name).cloned())))
            };
            settled.insert(job.source.clone(), outcome);
        }
        geometry
            .into_iter()
            .filter_map(|mut job| match settled.get(&job.source) {
                None => Some(job),
                Some(Ok(model)) => {
                    job.key = model.geometry_key(job.key);
                    if let Some(job) = &mut job.model {
                        job.model = Arc::clone(model);
                    }
                    Some(job)
                }
                Some(Err(reason)) => {
                    round.failed.push((job.name, reason.clone()));
                    None
                }
            })
            .collect()
    }

    /// The maps of the model published as `name` that this cycle will publish for no profile,
    /// each with the reason.
    fn lost_maps(&self, name: &str, model: &Model, round: &Round) -> BTreeMap<String, String> {
        let mut lost = BTreeMap::new();
        for map in &model.maps {
            let mut refusal = None;
            let published = self.config.profiles.iter().any(|&profile| {
                let binding = (format!("{name}{}", map.name), profile);
                refusal = refusal.or(round.refused.get(&binding));
                round.products.contains_key(&binding)
                    || self.published.contains_key(&binding)
                        && !round.refused.contains_key(&binding)
            });
            if published {
                continue;
            }
            let failure = round
                .failed
                .iter()
                .find(|(failed, _)| failed.strip_prefix(name) == Some(&map.name))
                .map(|(_, reason)| reason);
            let reason = failure.or(refusal).map_or("", String::as_str);
            let files: Vec<_> = map.files().map(|file| file.display().to_string()).collect();
            let image = if files.is_empty() {
                "its image".to_owned()
            } else {
                format!("its image {}", files.join(" or "))
            };
            lost.insert(
                map.name.clone(),
                format!("{image} cannot be used: {reason}"),
            );
        }
        lost
    }

    /// One texture job for each map and profile of the model published as `name`.
    pub(super) fn plan_maps(
        &self,
        name: &str,
        path: &Path,
        model: &Arc<Model>,
        files: &BTreeMap<PathBuf, ContentHash>,
        inputs: &[(PathBuf, ContentHash)],
        jobs: &mut Vec<Job>,
    ) {
        for (index, map) in model.maps.iter().enumerate() {
            let Some(identity) = map.identity(files) else {
                continue;
            };
            let mut inputs = inputs.to_vec();
            inputs.extend(
                map.files()
                    .filter_map(|file| Some((file.clone(), *files.get(file)?))),
            );
            for &profile in &self.config.profiles {
                // The encoded image decides the product, whichever model holds it.
                let key = action_key(
                    ProductKind::Texture,
                    profile,
                    self.config.quality,
                    map.role.linear(),
                    &[(PathBuf::from("model map"), identity)],
                );
                jobs.push(Job {
                    name: format!("{name}{}", map.name),
                    kind: ProductKind::Texture,
                    profile,
                    key,
                    source: self.config.source.join(path),
                    inputs: inputs.clone(),
                    model: Some(ModelJob {
                        model: Arc::clone(model),
                        part: ModelPart::Map(index),
                    }),
                    soil: None,
                });
            }
        }
    }

    /// One mesh job for each model that the level published as `name` draws. The geometry and what it
    /// wears decide the product, so a level saved with a house moved cooks nothing again.
    pub(super) fn plan_level(
        &self,
        name: &str,
        path: &Path,
        model: &Arc<Model>,
        inputs: &[(PathBuf, ContentHash)],
        jobs: &mut Vec<Job>,
    ) {
        let pieces = model.level.iter().flat_map(|level| level.pieces.iter());
        for (index, piece) in pieces.enumerate().filter(|(_, piece)| piece.drawn) {
            let key = action_key(
                ProductKind::Mesh,
                Profile::Portable,
                self.config.quality,
                false,
                &[(PathBuf::from("level model"), piece.print)],
            );
            jobs.push(Job {
                name: format!("{name}#{}", piece.name),
                kind: ProductKind::Mesh,
                profile: Profile::Portable,
                key: model.geometry_key(key),
                source: self.config.source.join(path),
                inputs: inputs.to_vec(),
                model: Some(ModelJob {
                    model: Arc::clone(model),
                    part: ModelPart::Piece(index),
                }),
                soil: None,
            });
        }
    }

    /// The jobs of a model that has clips: `<name>#skeleton`, `<name>#skin`, one
    /// `<name>#clip.<clip>` for each, `<name>#figure` when they are named for walking and one
    /// `<name>#cloth.<mesh>` for each mesh named for cloth on such a model. They publish together,
    /// so their names are returned.
    pub(super) fn plan_rig(
        &self,
        name: &str,
        path: &Path,
        model: &Arc<Model>,
        inputs: &[(PathBuf, ContentHash)],
        jobs: &mut Vec<Job>,
    ) -> Option<Vec<String>> {
        if model.clips.is_empty() {
            return None;
        }
        let walks = crate::figure::lacks(&model.clip_names(), model.figure.as_ref()).is_none();
        let cloths = if walks { &model.cloths[..] } else { &[] };
        let parts = [
            (
                "#skeleton".to_owned(),
                ProductKind::Skeleton,
                ModelPart::Rig,
            ),
            ("#skin".to_owned(), ProductKind::Skin, ModelPart::Rig),
        ]
        .into_iter()
        .chain(model.clips.iter().enumerate().map(|(index, clip)| {
            (
                format!("#clip.{}", clip.name),
                ProductKind::AnimationClip,
                ModelPart::Clip(index),
            )
        }))
        .chain(walks.then(|| {
            (
                "#figure".to_owned(),
                ProductKind::LocomotionSet,
                ModelPart::Rig,
            )
        }))
        .chain(cloths.iter().enumerate().map(|(index, cloth)| {
            (
                format!("#cloth.{cloth}"),
                ProductKind::ClothRig,
                ModelPart::Cloth(index),
            )
        }));
        let quality = self.config.quality;
        let mut family = Vec::with_capacity(3 + model.clips.len());
        for (suffix, kind, part) in parts {
            let mut inputs = inputs.to_vec();
            // Which clip this is decides the product as much as the file does.
            let mut which = format!("rig {}{suffix}", crate::rig::VERSION);
            if kind == ProductKind::LocomotionSet {
                which = format!("{which} {}", crate::figure::VERSION);
            }
            if kind == ProductKind::ClothRig {
                let gaits = crate::figure::VERSION;
                which = format!("{which} {gaits} {}", crate::cloth::VERSION);
            }
            let which = PathBuf::from(which);
            inputs.push((which, inputs[0].1));
            let key = action_key(kind, Profile::Portable, quality, false, &inputs);
            inputs.pop();
            let name = format!("{name}{suffix}");
            family.push(name.clone());
            jobs.push(Job {
                name,
                kind,
                profile: Profile::Portable,
                key: model.geometry_key(key),
                source: self.config.source.join(path),
                inputs,
                model: Some(ModelJob {
                    model: Arc::clone(model),
                    part,
                }),
                soil: None,
            });
        }
        Some(family)
    }
}
