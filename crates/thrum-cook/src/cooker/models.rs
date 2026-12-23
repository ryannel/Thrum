//! Planning a glTF model: its geometry waits on its buffers, and each of its maps is a texture job.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thrum_asset::{ContentHash, ProductKind};

use super::identity::action_key;
use super::{Cooker, Job, ModelJob};
use crate::CookError;
use crate::material::Model;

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
                        map: Some(index),
                    }),
                });
            }
        }
    }
}
