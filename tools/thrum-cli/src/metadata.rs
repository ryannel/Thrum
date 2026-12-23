use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::Value;

use crate::{Result, args::Mode, refusal::Refusal, source};

mod cache;

pub(super) use cache::{game_folder, matched};

fn backend(info: &Value, game: &Value, directory: &Path, offline: bool) -> Result<&'static str> {
    let engine = source::resolved_thrum(info, game)?;
    if let Some(metal) = declared_backend(info, game, engine) {
        return admitted(info, engine, metal);
    }
    // Metadata resolves the shared lockfile and unifies features across all
    // members. Ask Cargo for the SDK in this game's normal dependency tree,
    // with the same package selection as the actual run and rule probe.
    let output = query(directory, "tree", true, offline)
        .args([
            "-p",
            crate::rules::text(game, "id")?,
            "--edges",
            "normal",
            "--invert",
            crate::rules::text(engine, "id")?,
            "--depth",
            "0",
            "--format",
            "{f}",
            "--color",
            "never",
        ])
        .output()?;
    let features = stdout(&output)?;
    let metal = features
        .lines()
        .flat_map(|line| line.split(','))
        .any(|feature| feature == METAL);
    admitted(info, engine, metal)
}

const METAL: &str = "pinned-metal";

/// Whether the engine draws through the pinned Metal backend, where Cargo's metadata alone says
/// so. A new game's one plain dependency does, which saves its first start a Cargo run.
fn declared_backend(info: &Value, game: &Value, engine: &Value) -> Option<bool> {
    let names = |features: &Value| {
        let features = features.as_array()?;
        Some(features.iter().any(|feature| feature == METAL))
    };
    let resolved = info["resolve"]["nodes"]
        .as_array()?
        .iter()
        .find(|node| node["id"] == engine["id"])?;
    // Metadata adds up the features of every way the engine is used, so one it lacks is off.
    if !names(&resolved["features"])? {
        return Some(false);
    }
    let mut uses = game["dependencies"]
        .as_array()?
        .iter()
        .filter(|dependency| source::is_sdk(&dependency["name"]));
    let only = uses.next().filter(|_| uses.next().is_none())?;
    let always = only["kind"].is_null() && only["target"].is_null() && only["optional"] == false;
    (always && names(&only["features"])?).then_some(true)
}

fn admitted(info: &Value, engine: &Value, metal: bool) -> Result<&'static str> {
    if !metal {
        return Ok("portable");
    }
    if !source::has_wgpu_patches(info, engine) {
        return Err(source::patch_help().into());
    }
    Ok(METAL)
}

pub(super) fn admit_cook(directory: &Path, legacy: Option<&Path>) -> Result<()> {
    if cache::current(directory, legacy)?.is_some() {
        return Ok(());
    }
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

pub(super) fn matched_locked(
    directory: &Path,
    legacy: Option<&Path>,
) -> Result<std::sync::Arc<Value>> {
    if let Some(graph) = cache::current(directory, legacy)? {
        return Ok(graph);
    }
    let document = parse(&resolve(directory, true, legacy.is_some())?)?;
    source::require_match(&document, package(&document, directory)?, legacy)?;
    Ok(std::sync::Arc::new(document))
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
        .ok_or_else(|| {
            Refusal::new("no-game", "run this command from the game folder")
                .with("folder", directory.display().to_string())
                .into()
        })
}

fn resolve(directory: &Path, locked: bool, offline: bool) -> Result<Output> {
    Ok(query(directory, "metadata", locked, offline)
        .args(["--format-version", "1"])
        .output()?)
}

fn query(directory: &Path, subcommand: &str, locked: bool, offline: bool) -> Command {
    let mut cargo = Command::new("cargo");
    cargo
        .arg(subcommand)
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
    cargo
}

fn stdout(output: &Output) -> Result<&str> {
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    Ok(std::str::from_utf8(&output.stdout)?)
}

fn parse(output: &Output) -> Result<Value> {
    Ok(serde_json::from_str(stdout(output)?)?)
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::declared_backend;

    #[test]
    fn metadata_alone_names_the_backend_of_one_plain_dependency_only() {
        let engine = json!({"id": "engine"});
        let backend = |resolved: &[&str], dependencies: Value| {
            let info = json!({"resolve": {"nodes": [{"id": "engine", "features": resolved}]}});
            declared_backend(&info, &json!({"dependencies": dependencies}), &engine)
        };
        let uses = |field: &str, value: Value| {
            let mut dependency = json!({"name": env!("THRUM_SDK_PACKAGE"), "kind": null,
                "target": null, "optional": false, "features": ["pinned-metal"]});
            dependency[field] = value;
            dependency
        };
        let plain = uses("kind", Value::Null);
        assert_eq!(backend(&["pinned-metal"], json!([plain])), Some(true));
        // Another member of the workspace may be the one that asks for it.
        let other = uses("features", json!([]));
        assert_eq!(backend(&["pinned-metal"], json!([other])), None);
        assert_eq!(backend(&["play"], json!([other])), Some(false));
        for unclear in [
            json!([uses("kind", json!("dev"))]),
            json!([uses("target", json!("cfg(windows)"))]),
            json!([uses("optional", json!(true))]),
            json!([plain, plain]),
        ] {
            assert_eq!(backend(&["pinned-metal"], unclear), None);
        }
    }
}
