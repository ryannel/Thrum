use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use crate::{Result, catalog};

type Stamp = (Option<SystemTime>, u64);
type Files = BTreeMap<PathBuf, Stamp>;

/// Stable snapshots of build inputs; cooked outputs and generated catalog are not edit signals.
pub(super) struct Changes<'a> {
    base: &'a Path,
    tried: Files,
    pending: Option<(Files, Instant)>,
}

impl<'a> Changes<'a> {
    pub(super) fn new(base: &'a Path) -> Result<Self> {
        Ok(Self {
            base,
            tried: snapshot(base)?,
            pending: None,
        })
    }

    pub(super) fn ready(&mut self) -> Result<bool> {
        let current = snapshot(self.base)?;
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

fn snapshot(base: &Path) -> Result<Files> {
    let source = catalog::files(&base.join("src"))?;
    let content = catalog::files(&base.join("assets/content"))?;
    let manifest = base.join("Cargo.toml");
    let art = base.join("src/art.rs");
    let mut files = Files::new();
    for path in source
        .into_iter()
        .filter(|path| path != &art && path.extension().is_some_and(|ext| ext == "rs"))
        .chain(content)
        .chain([manifest])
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
