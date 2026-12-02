use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::Value;

use crate::{Result, source};

pub(super) fn matched(directory: &Path, legacy: Option<&Path>) -> Result<Value> {
    let output = resolve(directory, true, legacy.is_some())?;
    if output.status.success() {
        let document = parse(&output)?;
        source::require_match(&document, package(&document, directory)?, legacy)?;
        return Ok(document);
    }
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    let stale = diagnostic.contains("--locked")
        && (diagnostic.contains("lock file") || diagnostic.contains("lockfile"));
    if legacy.is_some() || (directory.join("Cargo.lock").exists() && !stale) {
        return parse(&output);
    }
    // Let Cargo resolve a missing or stale lockfile outside the game first.
    // A mismatched tool must never rewrite the game's lockfile.
    let scratch = Scratch::mirror(directory)?;
    let document = parse(&resolve(&scratch.0, false, false)?)?;
    source::require_match(&document, package(&document, &scratch.0)?, None)?;
    let document = parse(&resolve(directory, false, false)?)?;
    source::require_match(&document, package(&document, directory)?, None)?;
    Ok(document)
}

pub(super) fn package<'a>(metadata: &'a Value, directory: &Path) -> Result<&'a Value> {
    metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|game| {
            game["manifest_path"]
                .as_str()
                .and_then(|path| Path::new(path).parent())
                == Some(directory)
        })
        .ok_or_else(|| "run this command from the game folder".into())
}

fn resolve(directory: &Path, locked: bool, offline: bool) -> Result<Output> {
    let mut cargo = Command::new("cargo");
    cargo
        .args(["metadata", "--format-version", "1"])
        .current_dir(directory);
    if locked {
        cargo.arg("--locked");
    }
    if offline {
        cargo.arg("--offline");
    }
    Ok(cargo.output()?)
}

fn parse(output: &Output) -> Result<Value> {
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

struct Scratch(PathBuf);

impl Scratch {
    fn mirror(game: &Path) -> Result<Self> {
        let root = std::env::temp_dir()
            .canonicalize()?
            .join(format!("thrum-resolve-{}", std::process::id()));
        fs::create_dir(&root)?;
        let scratch = Self(root);
        for entry in fs::read_dir(game)? {
            let entry = entry?;
            let name = entry.file_name();
            if matches!(name.to_str(), Some("target" | ".git")) {
                continue;
            }
            if name == "Cargo.toml" || name == "Cargo.lock" {
                fs::copy(entry.path(), scratch.0.join(name))?;
            } else {
                link(&entry.path(), &scratch.0.join(name))?;
            }
        }
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(from, to)
}

#[cfg(windows)]
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::os::windows::fs::symlink_dir(from, to)
    } else {
        std::os::windows::fs::symlink_file(from, to)
    }
}
