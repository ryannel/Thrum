use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use crate::{
    Result, catalog,
    rules::{self, Cargo},
};
use serde_json::Value;

type Stamp = (Option<SystemTime>, u64);
type Files = BTreeMap<PathBuf, Stamp>;

/// Stable snapshots of build inputs; cooked outputs and generated catalog are not edit signals.
pub(super) struct Changes<'a> {
    base: &'a Path,
    workspace: PathBuf,
    rules: Option<(PathBuf, PathBuf)>,
    tried: Files,
    pending: Option<(Files, Instant)>,
}

impl<'a> Changes<'a> {
    pub(super) fn new(cargo: &'a Cargo<'_>) -> Result<Self> {
        let base = cargo.directory;
        let workspace = workspace(cargo.metadata, base);
        let rules = local_rules(cargo)?;
        Ok(Self {
            base,
            tried: snapshot(base, &workspace, rules.as_ref())?,
            workspace,
            rules,
            pending: None,
        })
    }

    pub(super) fn retarget(&mut self, cargo: &Cargo<'_>) -> Result<()> {
        let workspace = workspace(cargo.metadata, self.base);
        let rules = local_rules(cargo)?;
        if self.workspace != workspace || self.rules != rules {
            let mut tried = snapshot(self.base, &workspace, rules.as_ref())?;
            for (file, stamp) in &mut tried {
                if let Some(previous) = self.tried.get(file) {
                    *stamp = *previous;
                }
            }
            self.tried = tried;
            self.workspace = workspace;
            self.rules = rules;
        }
        Ok(())
    }

    pub(super) fn settling(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn ready(&mut self) -> Result<bool> {
        let current = snapshot(self.base, &self.workspace, self.rules.as_ref())?;
        if current == self.tried {
            self.pending = None;
            return Ok(false);
        }
        if let Some((previous, since)) = &self.pending
            && *previous == current
        {
            if since.elapsed() >= Duration::from_millis(150) {
                self.pending = None;
                self.tried = current;
                return Ok(true);
            }
            return Ok(false);
        }
        self.pending = Some((current, Instant::now()));
        Ok(false)
    }
}

fn workspace(metadata: &Value, base: &Path) -> PathBuf {
    metadata["workspace_root"]
        .as_str()
        .map_or_else(|| base.to_owned(), PathBuf::from)
}

fn local_rules(cargo: &Cargo<'_>) -> Result<Option<(PathBuf, PathBuf)>> {
    let Some((_, package)) = cargo.rules_package()? else {
        return Ok(None);
    };
    if !package["source"].is_null() {
        return Ok(None);
    }
    let manifest = PathBuf::from(rules::text(package, "manifest_path")?);
    let target = Path::new(rules::text(rules::target(package)?, "src_path")?);
    let source = target.parent().ok_or("rules target has no folder")?;
    Ok(Some((manifest, source.to_owned())))
}

fn snapshot(base: &Path, workspace: &Path, rules: Option<&(PathBuf, PathBuf)>) -> Result<Files> {
    let mut source = catalog::files(&base.join("src"))?;
    let content = catalog::files(&base.join("assets/content"))?;
    let mut manifests = vec![base.join("Cargo.toml"), workspace.join("Cargo.lock")];
    if base != workspace {
        manifests.push(workspace.join("Cargo.toml"));
    }
    if let Some((manifest, source_dir)) = rules {
        source.extend(catalog::files(source_dir)?);
        manifests.push(manifest.clone());
    }
    let art = base.join("src/art.rs");
    let mut files = Files::new();
    for path in source
        .into_iter()
        .filter(|path| path != &art && path.extension().is_some_and(|ext| ext == "rs"))
        .chain(content)
        .chain(manifests)
    {
        match fs::metadata(&path) {
            Ok(meta) => {
                files.insert(path, (meta.modified().ok(), meta.len()));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    // A track's list of layers is part of the catalog: a save that changes it builds and restarts
    // the game. Any other save of a `Music(..)` file is cooked and heard in the running game.
    for path in catalog::files(&base.join("assets"))? {
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".music.ron"))
            && let Ok(text) = fs::read_to_string(&path)
        {
            files.insert(path, (None, layers_stamp(&text)));
        }
    }
    Ok(files)
}

fn layers_stamp(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let list = text
        .find("layers")
        .and_then(|at| text[at..].find(']').map(|end| &text[at..=at + end]))
        .unwrap_or_default();
    let mut hasher = std::hash::DefaultHasher::new();
    list.split_whitespace()
        .for_each(|word| word.hash(&mut hasher));
    hasher.finish()
}
