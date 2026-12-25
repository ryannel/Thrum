//! One edition of a game: what a take keeps of its files, what a commit held, and the game of its
//! own that either becomes, to be built and played beside the files as they are now.
//!
//! The copy stands in the game's own target folder, which Git and the game's watcher leave alone,
//! and is removed when it is dropped. A path that leads out of the game's folder, as a checkout of
//! the engine does, leads to the same place from the copy. So the copy finds the engine that is
//! already built, and a package it shares with other games is the one that is there now.

use std::{
    collections::BTreeMap,
    fs::File,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

use toml_edit::{DocumentMut, Item, TableLike, value};

use crate::{
    Result, catalog,
    fs::{self, Run as _},
    rules, source,
};

/// Files by their paths in the game's folder, with `/` between the names.
pub(crate) type Files = BTreeMap<String, Vec<u8>>;

/// The manifest of the workspace that the game is a member of, beside the game's own files.
const WORKSPACE: &str = ".workspace/Cargo.toml";
/// What Cargo and the game's build read, apart from the folders `src` and `assets`.
const LOOSE: [&str; 2] = ["Cargo.toml", "build.rs"];
const FOLDERS: [&str; 2] = ["src", "assets"];
/// The most a take keeps of a game's files. A store holds a before and an after of far more games
/// than it would with every texture of a large one in it.
const MOST_KEPT: u64 = 64 * 1024 * 1024;

/// The dependency tables of a manifest or of a target in it.
const DEPENDENCIES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

fn read_manifest(folder: &Path) -> Result<DocumentMut> {
    let path = folder.join("Cargo.toml");
    let text = fs::read_to_string(&path).map_err(|why| format!("{}: {why}", path.display()))?;
    text.parse()
        .map_err(|why| format!("{}: {why}", path.display()).into())
}

/// The folder of the workspace that `game` is a member of, unless it is one of its own.
fn workspace_of(game: &Path, manifest: &DocumentMut) -> Option<PathBuf> {
    if manifest.contains_key("workspace") {
        return None;
    }
    let mut folders = game.ancestors().skip(1);
    let above = folders.find(|folder| {
        read_manifest(folder).is_ok_and(|manifest| manifest.contains_key("workspace"))
    })?;
    Some(above.to_owned())
}

/// Every dependency a manifest names, with the name it is used by.
fn dependencies(manifest: &mut DocumentMut) -> Vec<(String, &mut dyn TableLike)> {
    fn of<'a>(table: &'a mut dyn TableLike, found: &mut Vec<(String, &'a mut dyn TableLike)>) {
        for (name, item) in table.iter_mut() {
            let name = name.get().to_owned();
            if let Some(dependency) = item.as_table_like_mut() {
                found.push((name, dependency));
            }
        }
    }
    let mut found = Vec::new();
    for (key, item) in manifest.as_table_mut().iter_mut() {
        let key = key.get().to_owned();
        let Some(table) = item.as_table_like_mut() else {
            continue;
        };
        match key.as_str() {
            key if DEPENDENCIES.contains(&key) => of(table, &mut found),
            // Each registry, and each target, has a table of its own.
            "patch" => {
                for (_, registry) in table.iter_mut() {
                    if let Some(registry) = registry.as_table_like_mut() {
                        of(registry, &mut found);
                    }
                }
            }
            "target" => {
                for (_, target) in table.iter_mut() {
                    for (key, item) in target
                        .as_table_like_mut()
                        .into_iter()
                        .flat_map(|target| target.iter_mut())
                    {
                        if DEPENDENCIES.contains(&key.get())
                            && let Some(table) = item.as_table_like_mut()
                        {
                            of(table, &mut found);
                        }
                    }
                }
            }
            "workspace" => {
                if let Some(table) = table
                    .get_mut("dependencies")
                    .and_then(Item::as_table_like_mut)
                {
                    of(table, &mut found);
                }
            }
            _ => {}
        }
    }
    found
}

/// Where a path written in the manifest of `folder` leads, without asking the disk.
fn lead(folder: &Path, path: &str) -> PathBuf {
    let mut whole = folder.to_owned();
    for part in Path::new(path).components() {
        match part {
            Component::ParentDir => {
                whole.pop();
            }
            Component::CurDir => {}
            part => whole.push(part),
        }
    }
    whole
}

fn name_in(folder: &Path, file: &Path) -> Option<String> {
    let name = file.strip_prefix(folder).ok()?.to_str()?;
    Some(name.replace(std::path::MAIN_SEPARATOR, "/"))
}

/// The packages in the game's own folder that it is built from, such as its rules.
fn own_packages(game: &Path, manifest: &mut DocumentMut) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = dependencies(manifest)
        .iter()
        .filter_map(|(_, dependency)| dependency.get("path")?.as_str())
        .map(|path| lead(game, path))
        .filter(|folder| folder != game && folder.starts_with(game))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Read the game's files as they are now, if its rules are still those of `rule_set`, which are the
/// ones that the running game was built from.
pub(crate) fn as_built(game: &Path, rule_set: &str) -> std::result::Result<Files, String> {
    let said = |why: Box<dyn std::error::Error>| why.to_string();
    let mut manifest = read_manifest(game).map_err(said)?;
    let packages = own_packages(game, &mut manifest);
    let saved = identity(game, &manifest, &packages).map_err(said)?;
    if saved != rule_set {
        return Err(
            "the rules were edited after the game was built, so these files are not the turn's"
                .to_owned(),
        );
    }
    read(game, &manifest, &packages).map_err(said)?
}

/// The rule set that the game's files make as they are now.
pub(crate) fn saved_rules(game: &Path) -> Result<String> {
    let mut manifest = read_manifest(game)?;
    let packages = own_packages(game, &mut manifest);
    identity(game, &manifest, &packages)
}

/// What the game's package is called, which is the same in every copy of the game.
pub(crate) fn package(game: &Path) -> Result<String> {
    let manifest = read_manifest(game)?;
    let name = manifest
        .get("package")
        .and_then(|package| package.get("name"));
    let name = name.and_then(Item::as_str);
    Ok(name.ok_or("Cargo.toml names no package")?.to_owned())
}

/// The rule set that the saved files make.
fn identity(game: &Path, manifest: &DocumentMut, packages: &[PathBuf]) -> Result<String> {
    for package in packages {
        let own = read_manifest(package)?;
        let marked = own
            .get("package")
            .and_then(|package| package.get("metadata"))
            .and_then(|metadata| metadata.get("thrum"))
            .and_then(|thrum| thrum.get("rules"))
            .and_then(Item::as_bool);
        if marked == Some(true) {
            return rules::saved_identity(&library(package, &own), true);
        }
    }
    rules::saved_identity(&library(game, manifest), false)
}

fn library(folder: &Path, manifest: &DocumentMut) -> PathBuf {
    let named = manifest
        .get("lib")
        .and_then(|library| library.get("path"))
        .and_then(Item::as_str);
    let path = folder.join(named.unwrap_or("src/lib.rs"));
    if path.is_file() {
        path
    } else {
        folder.join("src/main.rs")
    }
}

fn read(
    game: &Path,
    manifest: &DocumentMut,
    packages: &[PathBuf],
) -> Result<std::result::Result<Files, String>> {
    let mut paths = Vec::new();
    for package in std::iter::once(game).chain(packages.iter().map(PathBuf::as_path)) {
        paths.extend(LOOSE.map(|name| package.join(name)));
        for folder in FOLDERS {
            paths.extend(catalog::files(&package.join(folder))?);
        }
    }
    let mut named = BTreeMap::new();
    for path in paths.into_iter().filter(|path| path.is_file()) {
        let hidden = path
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
        if !hidden && let Some(name) = name_in(game, &path) {
            named.insert(name, path);
        }
    }
    let workspace = workspace_of(game, manifest);
    if let Some(workspace) = &workspace {
        named.insert(WORKSPACE.to_owned(), workspace.join("Cargo.toml"));
    }
    let lockfile = workspace.as_deref().unwrap_or(game).join("Cargo.lock");
    if lockfile.is_file() {
        named.insert("Cargo.lock".to_owned(), lockfile);
    }
    let size = named
        .values()
        .map(|path| fs::metadata(path).map(|data| data.len()))
        .sum::<std::io::Result<u64>>()?;
    if size > MOST_KEPT {
        return Ok(Err(format!(
            "the game's files take {} MB, and a take keeps {} at most",
            size >> 20,
            MOST_KEPT >> 20
        )));
    }
    let files = named
        .into_iter()
        .map(|(name, path)| Ok((name, fs::read(path)?)))
        .collect::<std::io::Result<_>>()?;
    Ok(Ok(files))
}

/// A game made from an edition.
pub(crate) struct Copy {
    /// Everything that is removed at the end, with a file that says it is in use.
    folder: PathBuf,
    game: PathBuf,
    held: Option<File>,
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.held = None;
        let _removed = fs::remove_dir_all(&self.folder);
    }
}

impl Copy {
    /// Where the copy's game stands.
    pub(crate) fn game(&self) -> &Path {
        &self.game
    }

    /// Make a game of the files that a take kept.
    pub(crate) fn of_files(now: &Path, files: &Files) -> Result<Self> {
        let copy = Self::empty(now)?;
        for (name, bytes) in files {
            let inside = Path::new(name)
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
            if !inside {
                return Err(format!("{name} is not a file of the game's folder").into());
            }
            let path = if name == WORKSPACE {
                copy.folder.join("Cargo.toml")
            } else {
                copy.game.join(name)
            };
            fs::create_dir_all(path.parent().ok_or("a file has no folder")?)?;
            fs::write(path, bytes)?;
        }
        copy.settle(now)
    }

    /// Make a game of the files that Git has for it at `revision`. Returns the commit too, as its
    /// short name and subject.
    pub(crate) fn at_revision(now: &Path, revision: &str) -> Result<(Self, String)> {
        let git = |arguments: &[&str]| -> Result<String> {
            let output = Command::new("git")
                .arg("-C")
                .arg(now)
                .args(arguments)
                .run_and_read()?;
            if !output.status.success() {
                let why = String::from_utf8_lossy(&output.stderr);
                return Err(format!("git has no `{revision}` of this game: {}", why.trim()).into());
            }
            Ok(String::from_utf8(output.stdout)?.trim().to_owned())
        };
        let top = PathBuf::from(git(&["rev-parse", "--show-toplevel"])?);
        let commit = format!("{revision}^{{commit}}");
        let commit = git(&["rev-parse", "--verify", "--end-of-options", &commit])?;
        let named = git(&["log", "-1", "--format=%h %s", &commit])?;

        let copy = Self::empty(now)?;
        let inside = now
            .strip_prefix(fs::canonicalize(&top)?)
            .map_err(|_| "Git keeps this game elsewhere")?;
        let workspace = workspace_of(now, &read_manifest(now)?);
        let archive = copy.folder.join("archive.tar");
        let unpacked = copy.folder.join("archive");
        fs::create_dir_all(&unpacked)?;
        let mut pack = Command::new("git");
        pack.arg("-C").arg(&top).args(["archive", "--format=tar"]);
        pack.arg("--output").arg(&archive).arg(&commit).arg("--");
        // An empty path names nothing, and the whole tree is what the top folder means.
        pack.arg(if inside.as_os_str().is_empty() {
            Path::new(".")
        } else {
            inside
        });
        let above = workspace
            .as_deref()
            .and_then(|workspace| name_in(&fs::canonicalize(&top).ok()?, workspace));
        if let Some(above) = &above {
            pack.args(["Cargo.toml", "Cargo.lock"].map(|name| Path::new(above).join(name)));
        }
        finish(&mut pack, "git archive")?;
        finish(
            Command::new("tar")
                .arg("-xf")
                .arg(&archive)
                .arg("-C")
                .arg(&unpacked),
            "tar",
        )?;
        fs::remove_file(archive)?;
        fs::remove_dir(&copy.game)?;
        if let Some(above) = above {
            let above = unpacked.join(above);
            fs::rename(above.join("Cargo.toml"), copy.folder.join("Cargo.toml"))?;
            fs::rename(above.join("Cargo.lock"), copy.folder.join("Cargo.lock"))?;
        }
        fs::rename(unpacked.join(inside), &copy.game)?;
        if unpacked.exists() {
            fs::remove_dir_all(unpacked)?;
        }
        Ok((copy.settle(now)?, named))
    }

    fn empty(now: &Path) -> Result<Self> {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let root = now.join("target/beside");
        fs::create_dir_all(&root)?;
        sweep(&root)?;
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let folder = root.join(format!("{}-{made}", std::process::id()));
        fs::create_dir(&folder)?;
        let held = fs::create(folder.join("in-use"))?;
        held.lock()?;
        let folder = fs::canonicalize(folder)?;
        let game = folder.join("game");
        fs::create_dir(&game)?;
        Ok(Self {
            folder,
            game,
            held: Some(held),
        })
    }

    /// Make the manifests lead where they led from the game's own folder, and to the engine that
    /// the game names now, which is the only one this tool runs.
    fn settle(self, now: &Path) -> Result<Self> {
        let mut current = read_manifest(now)?;
        let mut manifest = read_manifest(&self.game)?;
        let above = workspace_of(now, &current);
        let shared = self.folder.join("Cargo.toml");
        let member = shared.is_file();
        let mut engine_moved = same_engine(&mut manifest, &mut current);

        for package in own_packages(&self.game, &mut manifest) {
            let from = now.join(package.strip_prefix(&self.game)?);
            let mut own = read_manifest(&package)?;
            same_engine(&mut own, &mut read_manifest(&from).unwrap_or_default());
            lead_as_before(&mut own, &from, &package);
            fs::write(package.join("Cargo.toml"), own.to_string())?;
        }
        lead_as_before(&mut manifest, now, &self.game);
        if !member && !manifest.contains_key("workspace") {
            // Without a table of its own Cargo would look for a workspace above this folder.
            manifest["workspace"] = toml_edit::table();
        }
        fs::write(self.game.join("Cargo.toml"), manifest.to_string())?;

        let root = if member { &self.folder } else { &self.game };
        if member {
            let above = above.as_deref().unwrap_or(now);
            let mut workspace = read_manifest(&self.folder)?;
            let kept = ["workspace", "patch", "profile"];
            workspace
                .as_table_mut()
                .retain(|key, _| kept.contains(&key));
            let mut other = read_manifest(above).unwrap_or_default();
            engine_moved |= same_engine(&mut workspace, &mut other);
            lead_as_before(&mut workspace, above, &self.folder);
            let table = &mut workspace["workspace"];
            table["members"] = value(toml_edit::Array::from_iter(["game"]));
            if let Some(table) = table.as_table_like_mut() {
                table.remove("exclude");
                table.remove("default-members");
            }
            fs::write(shared, workspace.to_string())?;
            let own = self.game.join("Cargo.lock");
            if own.is_file() {
                fs::rename(own, self.folder.join("Cargo.lock"))?;
            }
        }
        // An engine that moved on since has a lockfile of its own.
        let lockfile = above.as_deref().unwrap_or(now).join("Cargo.lock");
        if (engine_moved || !root.join("Cargo.lock").is_file()) && lockfile.is_file() {
            fs::copy(lockfile, root.join("Cargo.lock"))?;
        }
        Ok(self)
    }
}

/// Remove what a tool that was stopped left behind. A copy in use holds a lock.
fn sweep(root: &Path) -> Result<()> {
    for entry in fs::read_dir(root)?.flatten() {
        let free = fs::open(entry.path().join("in-use")).is_ok_and(|held| held.try_lock().is_ok());
        if free {
            let _removed = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

fn finish(command: &mut Command, name: &str) -> Result<()> {
    let output = command.run_and_read()?;
    if output.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&output.stderr);
    Err(format!("{name} failed: {}", why.trim()).into())
}

/// Write out the paths that a copy cannot follow from where it stands.
fn lead_as_before(manifest: &mut DocumentMut, from: &Path, copy: &Path) {
    for (_, dependency) in dependencies(manifest) {
        let Some(path) = dependency.get("path").and_then(Item::as_str) else {
            continue;
        };
        if Path::new(path).is_absolute() || lead(copy, path).join("Cargo.toml").is_file() {
            continue;
        }
        let whole = lead(from, path);
        dependency.insert("path", value(whole.to_string_lossy().into_owned()));
    }
}

/// Give a manifest the engine that `current` names, with its patches. Says whether it had another.
fn same_engine(manifest: &mut DocumentMut, current: &mut DocumentMut) -> bool {
    const PINS: [&str; 6] = ["git", "rev", "branch", "tag", "path", "version"];
    let is_engine = |name: &str, dependency: &dyn TableLike| {
        dependency
            .get("package")
            .and_then(Item::as_str)
            .unwrap_or(name)
            == source::SDK
    };
    let pins = |dependency: &dyn TableLike| {
        PINS.map(|pin| {
            dependency
                .get(pin)
                .map(|item| item.to_string().trim().to_owned())
        })
    };
    let engine = dependencies(current)
        .into_iter()
        .find(|(name, dependency)| {
            is_engine(name, *dependency) && dependency.get("workspace").is_none()
        })
        .map(|(_, dependency)| {
            (
                pins(dependency),
                PINS.map(|pin| dependency.get(pin).cloned()),
            )
        });
    let Some((named, items)) = engine else {
        return false;
    };
    let mut moved = false;
    for (name, dependency) in dependencies(manifest) {
        if !is_engine(&name, dependency)
            || dependency.get("workspace").is_some()
            || pins(dependency) == named
        {
            continue;
        }
        moved = true;
        for (pin, item) in PINS.iter().zip(&items) {
            match item {
                Some(item) => drop(dependency.insert(pin, item.clone())),
                None => drop(dependency.remove(pin)),
            }
        }
    }
    if moved {
        match current.get("patch") {
            Some(patch) => manifest["patch"] = patch.clone(),
            None => drop(manifest.as_table_mut().remove("patch")),
        }
    }
    moved
}

#[cfg(test)]
mod tests;
