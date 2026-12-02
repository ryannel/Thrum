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

type Stamp = (Option<SystemTime>, u64);
type Files = BTreeMap<PathBuf, Stamp>;

/// Stable snapshots of build inputs; cooked outputs and generated catalog are not edit signals.
pub(super) struct Changes<'a> {
    base: &'a Path,
    rules: Option<(PathBuf, PathBuf)>,
    tried: Files,
    pending: Option<(Files, Instant)>,
}

impl<'a> Changes<'a> {
    pub(super) fn new(cargo: &'a Cargo<'_>) -> Result<Self> {
        let base = cargo.directory;
        let rules = if let Some((_, package)) = cargo.rules_package()?
            && package["source"].is_null()
        {
            let manifest = PathBuf::from(rules::text(package, "manifest_path")?);
            let target = Path::new(rules::text(rules::target(package)?, "src_path")?);
            Some((
                manifest,
                target
                    .parent()
                    .ok_or("rules target has no folder")?
                    .to_owned(),
            ))
        } else {
            None
        };
        Ok(Self {
            base,
            tried: snapshot(base, rules.as_ref())?,
            rules,
            pending: None,
        })
    }

    pub(super) fn ready(&mut self) -> Result<bool> {
        let current = snapshot(self.base, self.rules.as_ref())?;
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

fn snapshot(base: &Path, rules: Option<&(PathBuf, PathBuf)>) -> Result<Files> {
    let mut source = catalog::files(&base.join("src"))?;
    let content = catalog::files(&base.join("assets/content"))?;
    let mut manifests = vec![base.join("Cargo.toml")];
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
    Ok(files)
}
