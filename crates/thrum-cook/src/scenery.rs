//! The file that tells a game's rules of its models and levels, made from everything in its
//! `assets/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use thrum_scenery::{Level, Scenery, Solids};

use crate::material::Model;
use crate::solid::{self, Study};
use crate::{CookError, document::guarded, level, mesh, sheet::sdk::model as listed};

/// What the rules are told of a game's models and levels.
#[derive(Debug, Default)]
pub struct SceneryFound {
    /// The bytes for `src/art.world`, or nothing for a game without models.
    pub bytes: Vec<u8>,
    /// What a maker should know of a file, by its name.
    pub notes: Vec<(String, String)>,
    /// How many shapes were worked out, and how many were known.
    pub made: [usize; 2],
}

/// Read every model and level under `root`, and take from `known`, the bytes that were made last,
/// what did not change. A file that cannot be read is left out, for the catalog to name.
///
/// # Errors
/// Reports an unreadable folder.
pub fn sdk_scenery(root: &Path, known: &[u8]) -> Result<SceneryFound, CookError> {
    let mut files = Vec::new();
    find(root, &mut files)?;
    files.sort_unstable();
    let known = Scenery::from_bytes(known).unwrap_or_default();
    let models: HashMap<_, _> = known
        .models
        .iter()
        .map(|held| ((&*held.model, held.source), held))
        .collect();
    let held = |name: &str, source: u64| models.get(&(name, source)).copied();
    let read: Vec<_> = files
        .par_iter()
        .filter_map(|path| guarded(|| one(root, path, &held)).ok())
        .collect();
    let mut found = SceneryFound::default();
    let mut scenery = Scenery::default();
    for file in read {
        found.notes.extend(
            file.studies
                .iter()
                .flat_map(|study| study.notes.iter())
                .map(|note| (file.name.clone(), note.clone())),
        );
        for study in file.studies {
            found.made[usize::from(study.known)] += 1;
            scenery.models.push(study.solids);
        }
        scenery.levels.extend(file.level.map(|level| {
            // Another Mac may round a turn another way. What was made from the same file stays.
            let mut held = known.levels.iter();
            let same = held.find(|held| held.source == level.source && held.name == level.name);
            same.cloned().unwrap_or(level)
        }));
    }
    if !scenery.models.is_empty() || !scenery.levels.is_empty() {
        found.bytes = scenery.to_bytes();
    }
    Ok(found)
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> Result<(), CookError> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in crate::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, files)?;
        } else if listed::is_model(&path) {
            files.push(path);
        }
    }
    Ok(())
}

/// One number for what the rules know of a file. A save that only paints it keeps the number.
pub(crate) fn world(root: &Path, path: &Path) -> Result<u64, CookError> {
    // Only what the shapes are made from is wanted, so each is taken as known.
    let any = Solids::default();
    let file = one(root, path, &|_, _| Some(&any))?;
    let mut hasher = solid::printer();
    for study in &file.studies {
        hasher.update(&study.solids.source.to_le_bytes());
    }
    let levels = file.level.map(|level| Level { source: 0, ..level });
    let levels = levels.into_iter().collect();
    let models = Vec::new();
    hasher.update(&Scenery { models, levels }.to_bytes());
    Ok(solid::printed(&hasher))
}

/// One file, as the rules know it.
pub(crate) struct File {
    pub(crate) name: String,
    pub(crate) studies: Vec<Study>,
    pub(crate) level: Option<Level>,
}

pub(crate) fn one<'k>(
    root: &Path,
    path: &Path,
    known: &(impl Fn(&str, u64) -> Option<&'k Solids> + Sync),
) -> Result<File, CookError> {
    let bytes = crate::fs::read(path)?;
    let own = path.strip_prefix(root).unwrap_or(path);
    let name = level::stem(own);
    let name = name
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    let model = Model::read(root, own, &bytes)?;
    let (document, buffers) = mesh::open(path)?;
    if let Some(outline) = &model.level {
        let studies = outline.studies(&document, &buffers, &model, known)?;
        let mut hasher = solid::printer();
        hasher.update(&level::VERSION.to_le_bytes());
        hasher.update(&bytes);
        for buffer in &buffers {
            hasher.update(&buffer.0);
        }
        let mut level = outline.level.clone();
        level.source = solid::printed(&hasher);
        return Ok(File {
            name,
            studies,
            level: Some(level),
        });
    }
    let parts = solid::Part::of(&mesh::everything(&document, &buffers, &model)?);
    let mut hasher = solid::printer();
    solid::print(&mut hasher, &parts);
    let source = solid::printed(&hasher);
    let study = if let Some(solids) = known(&name, source) {
        Study::known(solids, source)
    } else {
        let mut study = solid::study(&name, &parts);
        study.solids.source = source;
        study
    };
    Ok(File {
        name,
        studies: vec![study],
        level: None,
    })
}
