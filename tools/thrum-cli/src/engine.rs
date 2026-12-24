//! One engine build for each person, shared by every game.
//!
//! Cargo compiles the engine and its dependencies into each game's own target folder, which is
//! more than a minute before a new game's first picture. The first game to build an engine keeps
//! those units in the person's cache. Every later build with the same SDK revision (or checkout),
//! compiler, features and profile gets them put in its target folder before Cargo runs.
//!
//! Cargo stays the judge. It names a unit by everything that went into it and checks its
//! fingerprint, so a unit that does not fit is compiled in the game's folder as before. The game and
//! the packages it names by path never enter the cache, and two games never write to one folder.
//!
//! A program file is a hard link: macOS scans each new one before its first launch, and a link is
//! not new. Everything else is a copy, which APFS makes without copying any bytes, because Cargo
//! rewrites its own records in place. The engine's shared library is a copy too, and the host loads
//! the one in the cache: macOS reads all 130 MB again whenever the file gains a link.

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{Result, rules::Cargo, source, stages};

const DEFAULT_LIMIT: u64 = 10 << 30;
const UNUSED: Duration = Duration::from_hours(14 * 24);
/// Names the shared build a target folder was last filled from.
const MARKER: &str = ".thrum-engine";

/// What a person's environment says about shared builds and their compiler.
#[derive(Clone, Default)]
pub(crate) struct Settings {
    /// Where shared builds live. None keeps every build in its game's folder.
    folder: Option<PathBuf>,
    limit: Option<u64>,
    /// Variables that change what Cargo compiles, which the cache's names include.
    flags: Vec<(OsString, OsString)>,
    /// The person's own compiler wrapper, such as sccache.
    wrapper: Option<OsString>,
    cargo_home: Option<PathBuf>,
    /// Where a compiler given by name alone is found.
    path: Option<OsString>,
    /// Settings that cannot be used, and why.
    ignored: Vec<String>,
}

impl Settings {
    /// `THRUM_ENGINE_CACHE` moves the cache, and `off` turns it off.
    /// `THRUM_ENGINE_CACHE_GIB` changes the size it may reach.
    pub(crate) fn from_vars(vars: &[(OsString, OsString)], cargo_home: Option<&Path>) -> Self {
        let var = |name: &str| {
            vars.iter()
                .find(|(key, value)| key == name && !value.is_empty())
                .map(|(_, value)| value)
        };
        let mut ignored = Vec::new();
        let folder = match var("THRUM_ENGINE_CACHE") {
            Some(off) if off == "off" => None,
            Some(folder) if Path::new(folder).is_absolute() => Some(PathBuf::from(folder)),
            Some(folder) => {
                ignored.push(format!(
                    "THRUM_ENGINE_CACHE is {}, which is not a full path; each game builds its own engine",
                    folder.display()
                ));
                None
            }
            None if cfg!(target_os = "macos") => {
                var("HOME").map(|home| Path::new(home).join("Library/Caches/thrum/engine"))
            }
            None if cfg!(windows) => {
                var("LOCALAPPDATA").map(|local| Path::new(local).join("thrum/engine"))
            }
            None => var("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| var("HOME").map(|home| Path::new(home).join(".cache")))
                .map(|cache| cache.join("thrum/engine")),
        };
        let limit = var("THRUM_ENGINE_CACHE_GIB").and_then(|size| {
            let limit = size.to_str().and_then(|size| size.parse::<u64>().ok());
            if limit.is_none() {
                ignored.push(format!(
                    "THRUM_ENGINE_CACHE_GIB is {}, which is not a whole number; the limit stays {} GiB",
                    size.display(),
                    DEFAULT_LIMIT >> 30
                ));
            }
            limit.map(|size| size.saturating_mul(1 << 30))
        });
        let mut flags: Vec<_> = vars
            .iter()
            .filter(|(key, _)| {
                key.to_str().is_some_and(|key| {
                    key.ends_with("RUSTFLAGS")
                        || key.starts_with("CARGO_PROFILE_")
                        || key == "CARGO_INCREMENTAL"
                })
            })
            .cloned()
            .collect();
        flags.sort();
        Self {
            folder: folder.filter(|folder| folder.is_absolute()),
            limit,
            flags,
            wrapper: var("RUSTC_WRAPPER")
                .or_else(|| var("CARGO_BUILD_RUSTC_WRAPPER"))
                .cloned(),
            cargo_home: cargo_home.map(Path::to_owned),
            path: var("PATH").cloned(),
            ignored,
        }
    }

    /// Say which settings were ignored.
    pub(crate) fn report(&self) {
        for ignored in &self.ignored {
            let _reported = writeln!(std::io::stderr().lock(), "thrum: {ignored}");
        }
    }

    /// What a person's variables and Cargo's configuration files say about compiling in
    /// `directory`.
    pub(crate) fn choices(&self, directory: &Path) -> Vec<u8> {
        let mut choices = Vec::new();
        let mut add = |bytes: &[u8]| {
            choices.extend(bytes.len().to_le_bytes());
            choices.extend(bytes);
        };
        for (_, configuration) in self.configurations(directory) {
            add(configuration.as_bytes());
        }
        for (name, value) in &self.flags {
            add(name.as_encoded_bytes());
            add(value.as_encoded_bytes());
        }
        choices
    }

    /// The wrapper Cargo would use for a game in `directory`, from the environment or, as Cargo
    /// reads them, the nearest configuration file that names one.
    pub(crate) fn wrapper(&self, directory: &Path) -> Option<OsString> {
        self.wrapper.clone().or_else(|| {
            self.configurations(directory).find_map(|(base, text)| {
                let name = setting(&text, "build", "rustc-wrapper")?;
                Some(if name.contains('/') && Path::new(&name).is_relative() {
                    base.join(name).into()
                } else {
                    name.into()
                })
            })
        })
    }

    /// Cargo's configuration files that apply in `directory`, nearest first, each with the folder
    /// its relative paths start from.
    fn configurations(&self, directory: &Path) -> impl Iterator<Item = (PathBuf, String)> {
        let folders: Vec<_> = directory
            .ancestors()
            .map(|folder| folder.join(".cargo"))
            .chain(self.cargo_home.clone())
            .collect();
        folders.into_iter().filter_map(|folder| {
            ["config", "config.toml"].into_iter().find_map(|name| {
                let text = fs::read_to_string(folder.join(name)).ok()?;
                Some((folder.parent()?.to_owned(), text))
            })
        })
    }
}

/// A string setting in a small, conventional TOML file: `key = "value"` under `[table]`, or
/// `table.key = "value"` above any table. Anything unusual reads as absent.
fn setting(text: &str, table: &str, key: &str) -> Option<String> {
    let (mut current, dotted) = (String::new(), format!("{table}.{key}"));
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            name.trim_end_matches(']').trim().clone_into(&mut current);
        } else if let Some((name, value)) = line.split_once('=')
            && (current == table && name.trim() == key
                || current.is_empty() && name.trim() == dotted)
        {
            let value = value.trim();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            return value[1..].split(quote).next().map(str::to_owned);
        }
    }
    None
}

/// The `[profile..]` tables of a manifest, which change how Cargo compiles its dependencies.
fn profiles(manifest: &str) -> String {
    let mut inside = false;
    let mut found = String::new();
    for line in manifest.lines() {
        if line.trim_start().starts_with('[') {
            inside = line
                .trim_start()
                .trim_start_matches('[')
                .starts_with("profile");
        }
        if inside {
            found.push_str(line.trim());
            found.push('\n');
        }
    }
    found
}

/// Which of the tool's builds a shared build serves. Each has its own folder and its own way of
/// calling Cargo.
#[derive(Clone, Copy)]
pub(crate) enum Lane {
    /// The engine library and host that a running Mac game reloads into.
    Live,
    /// The rules checked on their own.
    Rules,
    /// The startup check, and the game as `thrum shot` and a fixed run launch it.
    Game,
    /// The windowless program that plays trials, whose rules are optimised.
    Playtest,
}

impl Lane {
    fn name(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Rules => "rules",
            Self::Game => "game",
            Self::Playtest => "playtest",
        }
    }
}

/// Whether the engine is part of the game's own workspace, whose target folder already serves
/// every game in it.
fn same_workspace(cargo: &Cargo<'_>, sdk: &Value) -> bool {
    sdk["source"].is_null()
        && sdk["manifest_path"]
            .as_str()
            .zip(cargo.metadata["workspace_root"].as_str())
            .is_none_or(|(manifest, workspace)| Path::new(manifest).starts_with(workspace))
}

/// One shared build and the lock that guards it.
struct Shared {
    folder: PathBuf,
    root: PathBuf,
    limit: u64,
    /// The engine's repository, when the game names a checkout. Its units change under the same
    /// names. A revision's never do.
    checkout: Option<PathBuf>,
}

/// Run a Cargo build that starts from the shared engine build, and keep what it had to compile.
///
/// Sharing never decides whether a build works. If the cache cannot be read or written, the game
/// builds in its own folder as Cargo would alone.
pub(crate) fn build(
    cargo: &Cargo<'_>,
    lane: Lane,
    target: &Path,
    run: impl FnOnce() -> Result<Vec<Value>>,
) -> Result<Vec<Value>> {
    let Some(shared) = Shared::find(cargo, lane) else {
        return run();
    };
    // A first build holds the lock, so a second game waits for it rather than repeating it.
    let first =
        stages::time("engine_ms", || shared.fill(target, waiting)).unwrap_or_else(|error| {
            shared.unusable(&*error);
            None
        });
    let artifacts = run()?;
    let workspace = Path::new(cargo.metadata["workspace_root"].as_str().unwrap_or("/"));
    if let Err(error) = shared
        .keep(workspace, target, &artifacts, first)
        .and_then(|()| shared.keep_lockfile(cargo, workspace))
    {
        shared.unusable(&*error);
    }
    Ok(artifacts)
}

fn waiting() {
    let _reported = writeln!(
        std::io::stderr().lock(),
        "thrum: another game is building this engine; waiting to share it"
    );
}

/// The cache itself, when this game uses it.
pub(crate) fn shared_folder(cargo: &Cargo<'_>) -> Option<PathBuf> {
    Shared::find(cargo, Lane::Live).map(|shared| shared.root)
}

impl Shared {
    fn find(cargo: &Cargo<'_>, lane: Lane) -> Option<Self> {
        let root = cargo.engine.folder.clone()?;
        let sdk = source::resolved_thrum(cargo.metadata, cargo.game).ok()?;
        // A person who builds outside the target folder has told Cargo where units go.
        let elsewhere = cargo.metadata["build_directory"]
            .as_str()
            .is_some_and(|folder| cargo.metadata["target_directory"] != folder);
        if elsewhere || same_workspace(cargo, sdk) {
            return None;
        }
        let revision = sdk["source"].as_str().or(sdk["manifest_path"].as_str())?;
        let mut hash = Sha256::new();
        let mut add = |bytes: &[u8]| {
            hash.update(bytes.len().to_le_bytes());
            hash.update(bytes);
        };
        add(b"thrum-engine-build-1");
        add(lane.name().as_bytes());
        add(revision.as_bytes());
        add(&compiler_identity(cargo));
        let node = cargo.metadata["resolve"]["nodes"]
            .as_array()?
            .iter()
            .find(|node| node["id"] == sdk["id"])?;
        add(node["features"].to_string().as_bytes());
        let workspace = Path::new(cargo.metadata["workspace_root"].as_str()?);
        let manifest = fs::read_to_string(workspace.join("Cargo.toml")).unwrap_or_default();
        add(profiles(&manifest).as_bytes());
        add(&cargo.engine.choices(cargo.directory));
        let hash = format!("{:x}", hash.finalize());
        let short: String = revision
            .rsplit(['#', '/'])
            .next()
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(10)
            .collect();
        Some(Self {
            folder: root.join(format!("{}-{short}-{}", lane.name(), &hash[..16])),
            root,
            limit: cargo.engine.limit.unwrap_or(DEFAULT_LIMIT),
            checkout: sdk["source"].is_null().then(|| {
                // `crates/thrum/Cargo.toml` in the repository.
                let manifest = Path::new(revision);
                manifest.ancestors().nth(3).unwrap_or(manifest).to_owned()
            }),
        })
    }

    fn unusable(&self, error: &dyn std::error::Error) {
        let _reported = writeln!(
            std::io::stderr().lock(),
            "thrum: the shared engine build in {} could not be used ({error}); this game builds its own",
            self.folder.display()
        );
    }

    fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.root)?;
        Ok(File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.folder.with_extension("lock"))?)
    }

    fn generation(&self) -> Option<String> {
        fs::read_to_string(self.folder.join("generation")).ok()
    }

    /// Put the shared units in `target`. With no shared build yet, return the lock that makes this
    /// the build others wait for. `waiting` is called before this waits for another game's build.
    fn fill(&self, target: &Path, waiting: impl FnOnce()) -> Result<Option<File>> {
        let marker = target.join(MARKER);
        if let Some(generation) = self.generation()
            && fs::read_to_string(&marker).is_ok_and(|filled| filled == generation)
        {
            self.used();
            return Ok(None);
        }
        let lock = self.lock()?;
        let mut waiting = Some(waiting);
        if lock.try_lock_shared().is_err() {
            // A finished build is only locked for the moment another game adds to it.
            if self.generation().is_none()
                && let Some(waiting) = waiting.take()
            {
                waiting();
            }
            lock.lock_shared()?;
        }
        if self.generation().is_none() {
            // Nobody has finished one. Take the lock alone, and look again: another game may have
            // finished while this one waited for it.
            lock.unlock()?;
            if lock.try_lock().is_err() {
                if let Some(waiting) = waiting {
                    waiting();
                }
                lock.lock()?;
            }
            if self.generation().is_none() {
                return Ok(Some(lock));
            }
        }
        let generation = self.generation().ok_or("the shared build went away")?;
        fs::create_dir_all(target)?;
        place(
            &self.folder.join("units"),
            target,
            self.checkout.is_some(),
            None,
        )?;
        fs::write(marker, generation)?;
        self.used();
        Ok(None)
    }

    fn used(&self) {
        let _stamped = fs::write(self.folder.join("used"), b"");
    }

    /// Whether a unit is the same for every game: it comes from a registry or a revision, or from
    /// the engine's checkout. The game and any package it names by path are not.
    fn shares(&self, workspace: &Path, artifact: &Value) -> bool {
        let id = artifact["package_id"].as_str().unwrap_or_default();
        let Some(path) = id.strip_prefix("path+file://") else {
            return !id.is_empty();
        };
        let path = artifact["manifest_path"]
            .as_str()
            .unwrap_or_else(|| path.split(['#', '?']).next().unwrap_or(path));
        self.checkout
            .as_ref()
            .is_some_and(|checkout| Path::new(path).starts_with(checkout))
            && !Path::new(path).starts_with(workspace)
    }

    /// Add the units this build compiled that other games can use.
    fn keep(
        &self,
        workspace: &Path,
        target: &Path,
        artifacts: &[Value],
        first: Option<File>,
    ) -> Result<()> {
        let (mut units, mut compiled) = (BTreeSet::new(), BTreeSet::new());
        for artifact in artifacts {
            if !self.shares(workspace, artifact) {
                continue;
            }
            let names: BTreeSet<_> = artifact["filenames"]
                .as_array()
                .into_iter()
                .flatten()
                .chain([&artifact["out_dir"]])
                .filter_map(Value::as_str)
                .filter_map(|path| unit(Path::new(path).strip_prefix(target).ok()?))
                .collect();
            if artifact["fresh"] == false {
                compiled.extend(names.iter().cloned());
            }
            units.extend(names);
        }
        if units.is_empty()
            || (compiled.is_empty() && first.is_none() && self.generation().is_some())
        {
            return Ok(());
        }
        let lock = if let Some(lock) = first {
            lock
        } else {
            let lock = self.lock()?;
            lock.lock()?;
            lock
        };
        let kept = self.folder.join("units");
        fs::create_dir_all(&kept)?;
        self.used();
        place(target, &kept, false, Some(&units))?;
        if self.checkout.is_some() {
            place(target, &kept, true, Some(&compiled))?;
        }
        let generation = format!(
            "{:?}-{}",
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?,
            std::process::id()
        );
        fs::write(self.folder.join("size"), size(&kept)?.to_string())?;
        self.used();
        fs::write(self.folder.join("generation"), &generation)?;
        fs::write(target.join(MARKER), generation)?;
        drop(lock);
        self.tidy()
    }

    /// Keep the versions this game resolved for the next new game with the same manifest, so that
    /// it needs the same units, and needs nothing from the network to choose them.
    fn keep_lockfile(&self, cargo: &Cargo<'_>, workspace: &Path) -> Result<()> {
        let name = crate::rules::text(cargo.game, "name")?;
        let manifest = fs::read_to_string(workspace.join("Cargo.toml"))?;
        let kept = self.root.join(lockfile_name(&manifest, name));
        if self.checkout.is_some() || kept.is_file() {
            return Ok(());
        }
        let lockfile = fs::read_to_string(workspace.join("Cargo.lock"))?;
        if let Some(lockfile) = relock(&lockfile, name, ANY_GAME) {
            let staged = kept.with_extension(format!("{}", std::process::id()));
            fs::write(&staged, lockfile)?;
            fs::rename(staged, kept)?;
        }
        Ok(())
    }

    /// Drop shared builds nobody has used for two weeks, then the least recently used ones until
    /// the rest fit the limit. A game keeps what it already has.
    fn tidy(&self) -> Result<()> {
        let mut builds = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let folder = entry?.path();
            // The folder is the person's choice, and may hold things that are not shared builds.
            if let Ok(used) = fs::metadata(folder.join("used")).and_then(|data| data.modified())
                && folder.join("units").is_dir()
                && folder != self.folder
            {
                let bytes = fs::read_to_string(folder.join("size")).unwrap_or_default();
                builds.push((used, bytes.parse::<u64>().unwrap_or(0), folder));
            }
        }
        builds.sort();
        let own = fs::read_to_string(self.folder.join("size"))?;
        let mut total = own.parse::<u64>()? + builds.iter().map(|build| build.1).sum::<u64>();
        for (used, bytes, folder) in builds {
            let forgotten = used.elapsed().is_ok_and(|age| age > UNUSED);
            if !forgotten && total <= self.limit {
                break;
            }
            // A build in use, or a first one still running, holds its lock.
            let lock = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(folder.with_extension("lock"))?;
            if lock.try_lock().is_ok() {
                fs::remove_dir_all(&folder)?;
                total -= bytes;
            }
        }
        Ok(())
    }

    /// Where a program the tool links against this engine is kept.
    fn program(&self, name: &str) -> PathBuf {
        self.folder.join("programs").join(name)
    }
}

/// Stands for the game's name in a kept lockfile. No package can have it.
const ANY_GAME: &str = "a new game";

fn lockfile_name(manifest: &str, game: &str) -> String {
    let manifest = manifest.replace(&format!("{game:?}"), &format!("{ANY_GAME:?}"));
    let mut hash = Sha256::new();
    hash.update(source::REVISION);
    hash.update(manifest);
    format!("{}.Cargo.lock", &format!("{:x}", hash.finalize())[..24])
}

/// Give a lockfile's own package another name and its place in Cargo's order. Cargo checks the
/// result as it does any lockfile, and resolves again if it does not fit.
pub(crate) fn relock(lockfile: &str, from: &str, to: &str) -> Option<String> {
    const HEAD: &str = "\n[[package]]\n";
    let (start, packages) = lockfile.split_once(HEAD)?;
    let (from, to) = (format!("name = {from:?}\n"), format!("name = {to:?}\n"));
    let mut packages: Vec<_> = packages
        .split(HEAD)
        .map(|package| package.trim_end().to_owned())
        .collect();
    if packages.iter().any(|package| package.starts_with(&to)) {
        return None;
    }
    let mut own = packages
        .iter_mut()
        .filter(|package| package.starts_with(&from));
    let game = own.next()?;
    if own.next().is_some() || game.contains("\nsource = ") {
        return None;
    }
    *game = game.replacen(&from, &to, 1);
    let name = |package: &String| package.lines().next().unwrap_or_default().to_owned();
    packages.sort_by_key(name);
    Some(format!(
        "{start}{HEAD}{}\n",
        packages.join(&format!("\n{HEAD}"))
    ))
}

impl Settings {
    /// The lockfile an earlier new game with this manifest resolved, for a game named `game`.
    pub(crate) fn lockfile(&self, manifest: &str, game: &str) -> Option<String> {
        let kept = self.folder.as_ref()?.join(lockfile_name(manifest, game));
        relock(&fs::read_to_string(kept).ok()?, ANY_GAME, game)
    }
}

/// Share one program the tool itself links against the shared engine, such as the Mac host. macOS
/// scans it once instead of once for each game.
pub(crate) fn program(
    cargo: &Cargo<'_>,
    lane: Lane,
    output: &Path,
    make: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if output.is_file() {
        return Ok(());
    }
    let name = output.file_name().and_then(|name| name.to_str());
    let kept = Shared::find(cargo, lane)
        .filter(|shared| shared.generation().is_some())
        .zip(name)
        .map(|(shared, name)| shared.program(name));
    if let Some(kept) = &kept
        && link(kept, output).is_ok()
    {
        return Ok(());
    }
    make()?;
    if let Some(kept) = kept
        && let Some(folder) = kept.parent()
    {
        // Another game may have kept the same program already.
        let _kept = fs::create_dir_all(folder).and_then(|()| link(output, &kept));
    }
    Ok(())
}

/// Where the cache keeps one of this game's files, if nothing will change it there. The units of a
/// checkout are replaced as somebody edits it.
pub(crate) fn kept(cargo: &Cargo<'_>, lane: Lane, file: &Path) -> Option<PathBuf> {
    let shared = Shared::find(cargo, lane).filter(|shared| shared.checkout.is_none())?;
    Some(shared.folder.join("units").join(file)).filter(|kept| kept.is_file())
}

/// What tells a compiler from the one that takes its place: the file its name leads to, and when
/// that was written.
pub(crate) fn compiler_identity(cargo: &Cargo<'_>) -> Vec<u8> {
    let named = Path::new(&cargo.compiler);
    let file = if named.components().count() > 1 {
        cargo.directory.join(named)
    } else {
        // Without rustup the compiler is only a name, which PATH leads to an installed version.
        let name = format!("{}{}", named.display(), std::env::consts::EXE_SUFFIX);
        cargo
            .path
            .as_ref()
            .or(cargo.engine.path.as_ref())
            .into_iter()
            .flat_map(std::env::split_paths)
            .map(|folder| cargo.directory.join(folder).join(&name))
            .find(|file| file.is_file())
            .unwrap_or_else(|| named.to_owned())
    };
    let file = file.canonicalize().unwrap_or(file);
    // Cargo builds the engine again for another name of the same compiler.
    let mut identity = cargo.compiler.as_encoded_bytes().to_owned();
    identity.extend(file.as_os_str().as_encoded_bytes());
    if let Ok(data) = fs::metadata(&file) {
        identity.extend(data.len().to_le_bytes());
        identity.extend(format!("{:?}", data.modified().ok()).into_bytes());
    }
    // A version manager's stand-in stays the same file while the compiler it starts changes.
    let stand_in = file.file_stem().is_none_or(|name| name != "rustc")
        || file.with_file_name("rustup").is_file();
    if stand_in
        && let Ok(version) = Command::new(&cargo.compiler)
            .arg("-vV")
            .current_dir(cargo.directory)
            .output()
    {
        identity.extend(version.stdout);
    }
    identity
}

/// Cargo's name for the unit a path belongs to: sixteen hexadecimal digits, either a folder of
/// their own (Cargo 1.100) or the end of a file or folder name (before it).
fn unit(path: &Path) -> Option<String> {
    path.components().rev().find_map(|part| {
        let name = part.as_os_str().to_str()?;
        let stem = name.split('.').next()?;
        let hash = stem.get(stem.len().checked_sub(16)?..)?;
        let alone = stem.len() == 16 || stem.as_bytes()[stem.len() - 17] == b'-';
        (alone
            && hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then(|| hash.to_owned())
    })
}

/// A unit's files, relative to the target folder.
struct Unit {
    path: PathBuf,
    /// Cargo's record that the unit is complete. It goes last.
    record: bool,
}

/// Put the units of one target folder in another, each whole or not at all.
fn place(from: &Path, to: &Path, replace: bool, only: Option<&BTreeSet<String>>) -> Result<()> {
    let mut found = Vec::new();
    for profile in [PathBuf::new()].into_iter().chain(
        // `--target host-tuple` adds a folder named after the processor and system.
        folders(from)?
            .into_iter()
            .filter(|name| from.join(name).join("debug").is_dir()),
    ) {
        units(from, &profile.join("debug"), &mut found)?;
    }
    found.retain(|found| {
        only.is_none_or(|only| unit(&found.path).is_some_and(|name| only.contains(&name)))
            && (replace || !to.join(&found.path).exists())
    });
    let (records, contents): (Vec<_>, Vec<_>) = found.into_iter().partition(|unit| unit.record);
    for list in [contents, records] {
        let next = AtomicUsize::new(0);
        let failed = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..std::thread::available_parallelism()
                .map_or(4, usize::from)
                .min(8)
            {
                scope.spawn(|| {
                    while let Some(unit) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Err(error) = place_one(&from.join(&unit.path), &to.join(&unit.path))
                        {
                            *failed.lock().expect("a failed copy") = Some(error);
                        }
                    }
                });
            }
        });
        if let Some(error) = failed.into_inner().expect("a failed copy") {
            return Err(error.into());
        }
    }
    Ok(())
}

fn folders(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    match fs::read_dir(root) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    found.push(entry.file_name().into());
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    Ok(found)
}

/// List the units under `profile`, such as `debug`, in either of Cargo's layouts.
fn units(root: &Path, profile: &Path, found: &mut Vec<Unit>) -> std::io::Result<()> {
    let build = profile.join("build");
    for name in folders(&root.join(&build))? {
        let package = build.join(name);
        if unit(&package).is_some() {
            found.push(Unit {
                path: package,
                record: false,
            });
            continue;
        }
        for hash in folders(&root.join(&package))? {
            let path = package.join(hash);
            if unit(&path).is_some() {
                found.push(Unit {
                    path,
                    record: false,
                });
            }
        }
    }
    for (folder, record) in [("deps", false), (".fingerprint", true)] {
        let folder = profile.join(folder);
        let Ok(entries) = fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for entry in entries {
            let path = folder.join(entry?.file_name());
            if unit(&path).is_some() {
                found.push(Unit { path, record });
            }
        }
    }
    Ok(())
}

/// Copy one file or folder beside its destination, then move it into place.
fn place_one(from: &Path, to: &Path) -> std::io::Result<()> {
    let parent = to.parent().expect("a unit has a folder");
    fs::create_dir_all(parent)?;
    let name = to.file_name().expect("a unit has a name").to_string_lossy();
    let staged = parent.join(format!(".{name}.{}", std::process::id()));
    copy(from, &staged)?;
    if to.is_dir() {
        fs::remove_dir_all(to)?;
    }
    fs::rename(&staged, to)
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let data = fs::symlink_metadata(from)?;
    if data.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    let engine = from
        .file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"libthrum-"));
    if executable(&data) && !engine {
        return link(from, to);
    }
    fs::copy(from, to)?;
    // Cargo compares a unit's files by their times.
    File::options()
        .write(true)
        .open(to)?
        .set_modified(data.modified()?)
}

#[cfg(unix)]
fn executable(data: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    data.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_: &fs::Metadata) -> bool {
    false
}

/// Link one file, or copy it to another volume.
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::hard_link(from, to) {
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
            let modified = fs::metadata(from)?.modified()?;
            fs::copy(from, to)?;
            File::open(to)?.set_modified(modified)
        }
        result => result,
    }
}

fn size(root: &Path) -> std::io::Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let data = entry.metadata()?;
        total += if data.is_dir() {
            size(&entry.path())?
        } else {
            data.len()
        };
    }
    Ok(total)
}

#[cfg(test)]
mod tests;
