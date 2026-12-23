//! Planning a glTF model: its geometry waits on its buffers, and each of its maps is a texture job.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thrum_asset::{ContentHash, ProductKind, Profile};

use super::identity::action_key;
use super::{Cooker, Job, ModelJob, ModelPart};
use crate::CookError;
use crate::material::Model;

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
        let key = (path.to_path_buf(), hash);
        let model = if let Some(model) = self.models.get(&key) {
            Arc::clone(model)
        } else {
            let root = &self.config.source;
            let bytes = std::fs::read(root.join(path))?;
            if ContentHash::of(&bytes) != hash {
                return Err(CookError::SourceChanged);
            }
            let model = Arc::new(Model::read(root, path, &bytes)?);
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
            .flat_map(crate::material::Map::files)
            .all(|file| files.contains_key(file))
        {
            return Ok(model);
        }
        Ok(Arc::new(model.available(files)))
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
                });
            }
        }
    }

    /// The jobs of a model that has clips: `<name>#skeleton`, `<name>#skin` and one
    /// `<name>#clip.<clip>` for each. They publish together, so their names are returned.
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
        }));
        let quality = self.config.quality;
        let mut family = Vec::with_capacity(2 + model.clips.len());
        for (suffix, kind, part) in parts {
            let mut inputs = inputs.to_vec();
            // Which clip this is decides the product as much as the file does.
            let which = PathBuf::from(format!("rig {}{suffix}", crate::rig::VERSION));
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
            });
        }
        Some(family)
    }
}
