use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::Value;

use crate::{Result, args::Mode, source};

pub(super) fn matched(directory: &Path, legacy: Option<&Path>, mode: Mode) -> Result<Value> {
    let web = mode == Mode::Web;
    let document = resolve_match(directory, legacy, true).map_err(|error| {
        let diagnostic = error.to_string();
        source::backend_resolution_help(&diagnostic, web)
            .map_or(error, |help| format!("{diagnostic}\n\n{help}").into())
    })?;
    if !web {
        source::backend(&document, package(&document, directory)?)?;
    }
    Ok(document)
}

pub(super) fn admit_cook(directory: &Path, legacy: Option<&Path>) -> Result<()> {
    resolve_match(directory, legacy, false).map(|_| ())
}

fn resolve_match(directory: &Path, legacy: Option<&Path>, update_lock: bool) -> Result<Value> {
    let output = resolve(directory, true, legacy.is_some())?;
    if output.status.success() {
        let document = parse(&output)?;
        source::require_match(&document, package(&document, directory)?, legacy)?;
        return Ok(document);
    }
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    let stale = diagnostic.contains("--locked")
        && (diagnostic.contains("lock file") || diagnostic.contains("lockfile"));
    if legacy.is_some() {
        return parse(&output);
    }
    // Let Cargo resolve a missing or stale lockfile outside the game first.
    // A mismatched tool must never rewrite the game's lockfile.
    let workspace = workspace_root(directory)?;
    if workspace.join("Cargo.lock").exists() && !stale {
        return parse(&output);
    }
    let (_scratch, copied_workspace) = Scratch::mirror(&workspace, directory)?;
    let member = copied_workspace.join(directory.strip_prefix(&workspace)?);
    let document = parse(&resolve(&member, false, false)?)?;
    source::require_match(&document, package(&document, &member)?, None)?;
    if !update_lock {
        return Ok(document);
    }
    let document = parse(&resolve(directory, false, false)?)?;
    source::require_match(&document, package(&document, directory)?, None)?;
    Ok(document)
}

pub(super) fn matched_locked(directory: &Path, legacy: Option<&Path>) -> Result<Value> {
    let document = parse(&resolve(directory, true, legacy.is_some())?)?;
    source::require_match(&document, package(&document, directory)?, legacy)?;
    Ok(document)
}

fn workspace_root(directory: &Path) -> Result<PathBuf> {
    let output = Command::new("cargo")
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(directory)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    let manifest = std::str::from_utf8(&output.stdout)?.trim();
    Ok(Path::new(manifest)
        .parent()
        .ok_or("Cargo did not report a workspace root")?
        .canonicalize()?)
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
        // Even locked metadata can update target/.rustc_info.json.
        // The build directory must be untouched until identity is accepted.
        .env("CARGO_CACHE_RUSTC_INFO", "0")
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
    fn mirror(workspace: &Path, game: &Path) -> Result<(Self, PathBuf)> {
        let root = std::env::temp_dir()
            .canonicalize()?
            .join(format!("thrum-resolve-{}", std::process::id()));
        fs::create_dir(&root)?;
        let scratch = Self(root);
        // Keep the workspace's whole ancestor path so `../` dependencies
        // work at any depth. Only the workspace and its game branch need
        // writable copies. Siblings at each level are read-only inputs to
        // Cargo metadata, just like local dependencies inside the workspace.
        let filesystem = workspace.ancestors().last().ok_or("no filesystem root")?;
        let mut source = filesystem.to_path_buf();
        let mut dest = scratch.0.clone();
        for component in workspace.strip_prefix(filesystem)?.components() {
            let next = component.as_os_str();
            for entry in fs::read_dir(&source)? {
                let entry = entry?;
                if entry.file_name() != next && entry.path() != scratch.0 {
                    link(&entry.path(), &dest.join(entry.file_name()))?;
                }
            }
            source.push(next);
            dest.push(next);
            fs::create_dir(&dest)?;
        }
        mirror_branch(workspace, &dest, game.strip_prefix(workspace)?)?;
        // Keep the cleanup root distinct from the writable workspace copy.
        Ok((scratch, dest))
    }
}

// Keep real directories along the path Cargo searches for the member's
// workspace. Other members and local dependencies stay available as inputs.
fn mirror_branch(source: &Path, dest: &Path, member: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(name.to_str(), Some("target" | ".git")) {
            continue;
        }
        let to = dest.join(&name);
        if let Ok(rest) = member.strip_prefix(&name) {
            fs::create_dir(&to)?;
            mirror_branch(&entry.path(), &to, rest)?;
        } else if name == "Cargo.toml" || name == "Cargo.lock" {
            fs::copy(entry.path(), to)?;
        } else {
            link(&entry.path(), &to)?;
        }
    }
    Ok(())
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
