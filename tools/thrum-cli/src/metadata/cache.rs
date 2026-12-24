//! A process runs one game. Keep only the most recent validated graph,
//! shared with the cook thread. Recheck content, including absent files, so
//! editors that replace a file or preserve its timestamp cannot fool it.
use super::{Path, PathBuf, Refusal, Result, Value, fs};
use std::{
    collections::BTreeSet,
    io::ErrorKind,
    sync::{Arc, Mutex},
};

static GRAPH: Mutex<Option<Graph>> = Mutex::new(None);

struct Graph {
    directory: PathBuf,
    legacy: Option<PathBuf>,
    inputs: Vec<(PathBuf, Option<Vec<u8>>)>,
    metadata: Arc<Value>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

impl Graph {
    fn new(directory: &Path, legacy: Option<&Path>, document: Value) -> Result<Self> {
        let workspace = document["workspace_root"]
            .as_str()
            .map_or(directory, Path::new);
        let mut paths = BTreeSet::from([
            workspace.join("Cargo.toml"),
            workspace.join("Cargo.lock"),
            directory.join("Cargo.toml"),
        ]);
        for folder in directory.ancestors() {
            paths.insert(folder.join(".cargo/config.toml"));
            paths.insert(folder.join(".cargo/config"));
        }
        for package in document["packages"].as_array().into_iter().flatten() {
            if package["source"].is_null()
                && let Some(manifest) = package["manifest_path"].as_str()
            {
                paths.insert(PathBuf::from(manifest));
            }
        }
        let inputs = paths
            .into_iter()
            .map(|path| Ok((path.clone(), read(&path)?)))
            .collect::<Result<_>>()?;
        Ok(Self {
            directory: directory.to_owned(),
            legacy: legacy.map(Path::to_owned),
            inputs,
            metadata: Arc::new(document),
        })
    }

    fn fresh(&self, directory: &Path, legacy: Option<&Path>) -> Result<bool> {
        if self.directory != directory || self.legacy.as_deref() != legacy {
            return Ok(false);
        }
        for (path, previous) in &self.inputs {
            if read(path)? != *previous {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Refuse a folder that cannot hold a game. Cargo would use a workspace above it, or say only
/// that it found no manifest.
pub(crate) fn game_folder(directory: &Path) -> std::result::Result<(), Refusal> {
    if directory.join("Cargo.toml").is_file() {
        return Ok(());
    }
    Err(Refusal::new(
        "no-game",
        "there is no game here. Run this command from the game folder, or make a game with thrum new",
    )
    .with("folder", directory.display().to_string()))
}

pub(crate) fn matched(directory: &Path, legacy: Option<&Path>) -> Result<Arc<Value>> {
    game_folder(directory)?;
    let mut slot = GRAPH.lock().expect("game graph");
    if let Some(graph) = slot.as_ref()
        && graph.fresh(directory, legacy)?
    {
        return Ok(Arc::clone(&graph.metadata));
    }
    let document = super::resolve_match(directory, legacy, true)?;
    let graph = slot.insert(Graph::new(directory, legacy, document)?);
    Ok(Arc::clone(&graph.metadata))
}

pub(super) fn current(directory: &Path, legacy: Option<&Path>) -> Result<Option<Arc<Value>>> {
    let slot = GRAPH.lock().expect("game graph");
    if let Some(g) = slot.as_ref()
        && g.fresh(directory, legacy)?
    {
        return Ok(Some(Arc::clone(&g.metadata)));
    }
    Ok(None)
}
