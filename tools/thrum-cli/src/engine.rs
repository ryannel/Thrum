//! The compiled engine that a game's builds use.
//!
//! A [set] is made once for every game on the computer. A plain `cargo build` finds it through the
//! SDK's build script. The tool finds it by the same code and answers Cargo in the script's place, so
//! Cargo compiles the game and nothing else, and macOS has no new script to scan.
//!
//! On a Mac the set also gets the library and the program that a running game reloads into. Both are
//! linked from its crates, once.

mod set;

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, PoisonError},
};

use crate::{Result, refusal::Refusal, rules::Cargo, source, stages};

pub use set::compile_one;
pub(crate) use set::{Checkout, Fit, Set};

/// What a person's environment says about compiling.
#[derive(Clone, Default)]
pub(crate) struct Settings {
    /// Variables that change what Cargo compiles.
    flags: Vec<(OsString, OsString)>,
    /// The person's own compiler wrapper, such as sccache.
    wrapper: Option<OsString>,
    cargo_home: Option<PathBuf>,
    /// Where a compiler given by name alone is found.
    path: Option<OsString>,
    /// Variables that say where the compiled engine is kept.
    places: Vec<(OsString, OsString)>,
}

impl Settings {
    pub(crate) fn from_vars(vars: &[(OsString, OsString)], cargo_home: Option<&Path>) -> Self {
        let var = |name: &str| {
            let mut vars = vars.iter();
            let found = vars.find(|(key, value)| key == name && !value.is_empty());
            found.map(|(_, value)| value.clone())
        };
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
            flags,
            wrapper: var("RUSTC_WRAPPER").or_else(|| var("CARGO_BUILD_RUSTC_WRAPPER")),
            cargo_home: cargo_home.map(Path::to_owned),
            path: var("PATH"),
            places: ["THRUM_HOME", "HOME", "USERPROFILE"]
                .into_iter()
                .filter_map(|name| Some((name.into(), var(name)?)))
                .collect(),
        }
    }

    /// The folder of everything that serves every game: `THRUM_HOME`, or `.thrum` in the person's.
    pub(crate) fn home(&self) -> Result<PathBuf> {
        let variable = |name: &str| {
            let mut places = self.places.iter();
            let place = places.find(|(place, _)| place == name);
            place.map(|(_, value)| value.clone())
        };
        Ok(set::home(variable)?)
    }

    /// The folder of the tool's own programs, which macOS then scans once for all games.
    pub(crate) fn programs(&self) -> Result<PathBuf> {
        Ok(self.home()?.join("programs"))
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

    /// Whether a panic ends a game in `workspace` instead of unwinding, as Cargo reads its `profile`.
    fn aborts(&self, workspace: &Path, profile: &str) -> bool {
        let variable = format!("CARGO_PROFILE_{}_PANIC", profile.to_uppercase());
        let mut flags = self.flags.iter();
        let table = format!("profile.{profile}");
        let manifest = fs::read_to_string(workspace.join("Cargo.toml")).unwrap_or_default();
        let said = flags
            .find(|(name, _)| *name == *variable)
            .and_then(|(_, value)| value.to_str().map(str::to_owned))
            .or_else(|| {
                let mut files = self.configurations(workspace);
                files.find_map(|(_, text)| setting(&text, &table, "panic"))
            })
            .or_else(|| setting(&manifest, &table, "panic"));
        said.is_some_and(|said| said == "abort")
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

/// The crate that ties a page's program to the browser.
const BROWSER: &str = "wasm-bindgen";

/// The game's own dependency that leads to a crate, in what `cargo tree --invert` says of that crate:
/// a line of depth and package for each step from it up to the game.
fn brings(tree: &str, game: &str) -> Option<String> {
    let mut steps = tree.lines().filter_map(|line| line.split(' ').nth(1));
    let mut last = None;
    steps.find_map(|package| {
        let before = last.replace(package);
        (package == game).then_some(before?.to_owned())
    })
}

/// The target of a page in Chrome.
pub(crate) const PAGE: &str = "wasm32-unknown-unknown";

/// Who a build is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Somebody who is making the game.
    Making,
    /// The people who will play it.
    Shipping,
}

impl Cargo<'_> {
    /// Have a Cargo command use the compiled engine, on `target` or this computer. None is the
    /// repository's own examples, which compile the engine with themselves.
    pub(crate) fn use_engine(
        &self,
        command: &mut Command,
        target: Option<&str>,
        stage: Stage,
    ) -> Result<Option<Set>> {
        if target == Some(PAGE) && self.engine_source()?.is_some() {
            self.one_way_to_the_browser()?;
        }
        let Some(set) = self.engine_set(target, stage)? else {
            return Ok(None);
        };
        let target = target.map_or_else(|| self.host(), |target| Ok(target.to_owned()))?;
        // Cargo then neither compiles nor runs the build script that would say this.
        let searches = set.searches();
        let marked = format!("thrum_set={:?}", set.mark);
        for (key, values) in [
            ("rustc-link-search", &searches[..]),
            ("rustc-cfg", &[marked]),
        ] {
            command.arg("--config");
            command.arg(format!("target.{target}.thrum.{key}={values:?}"));
        }
        Ok(Some(set))
    }

    /// Refuse a game whose page would hold two copies of `wasm-bindgen`, which do not link.
    fn one_way_to_the_browser(&self) -> Result<()> {
        let packages = self.metadata["packages"].as_array();
        let mut names = packages.into_iter().flatten().map(|it| &it["name"]);
        if !names.any(|name| name == BROWSER) {
            return Ok(());
        }
        // Cargo knows whether that is for a page or only for other targets.
        let mut tree = self.command("tree");
        tree.args(["--target", PAGE, "--edges", "normal", "--invert", BROWSER]);
        let tree = tree
            .args(["--prefix", "depth", "--format", " {p}"])
            .output()?;
        let tree = String::from_utf8_lossy(&tree.stdout);
        let game = self.game["name"].as_str().unwrap_or_default();
        let Some(brings) = brings(&tree, game) else {
            return Ok(());
        };
        Err(Refusal::new(
            "second-browser-binding",
            format!(
                "a page has room for one copy of {BROWSER}, which the engine brings, and {brings} in this game's Cargo.toml brings another. Leave {brings} out, or keep it from the page with [target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]"
            ),
        )
        .into())
    }

    /// The compiled engine for this game, made first where it is not there or is out of date.
    pub(crate) fn engine_set(&self, target: Option<&str>, stage: Stage) -> Result<Option<Set>> {
        let Some(checkout) = self.engine_source()? else {
            return Ok(None);
        };
        let fit = self.fit(target, stage)?;
        Ok(Some(stages::time("engine_ms", || checkout.set(&fit))?))
    }

    /// What the engine has to agree with a build of this game about.
    pub(crate) fn fit(&self, target: Option<&str>, stage: Stage) -> Result<Fit> {
        let shipping = stage == Stage::Shipping;
        let profile = if shipping { "release" } else { "dev" };
        let workspace = self.metadata["workspace_root"].as_str().unwrap_or("/");
        let beside = Path::new(&self.compiler).with_file_name("cargo");
        Ok(Fit {
            target: target.map_or_else(|| self.host(), |target| Ok(target.to_owned()))?,
            ship: shipping,
            abort: self.engine.aborts(Path::new(workspace), profile),
            compiler: self.compiler.clone(),
            identity: self.compiler_says()?,
            cargo: if beside.is_file() {
                beside.into()
            } else {
                "cargo".into()
            },
            wrapper: self.engine.wrapper(self.directory),
            home: self.engine.home()?,
            shows: true,
        })
    }

    /// The folder with the module that mixes a page's sound, and the scripts that load it.
    pub(crate) fn sound_mix(&self, stage: Stage) -> Result<PathBuf> {
        if let Some(set) = self.engine_set(Some(PAGE), stage)? {
            return Ok(set.folder.join("sound"));
        }
        // One of this repository's examples, whose engine is no set.
        let engine = source::resolved_thrum(self.metadata, self.game)?;
        let manifest = Path::new(engine["manifest_path"].as_str().unwrap_or_default());
        let root = manifest.ancestors().nth(3).unwrap_or(manifest);
        let target = self.metadata["target_directory"].as_str();
        let target = Path::new(target.ok_or("Cargo metadata omitted target_directory")?);
        let work = target.join("thrum-sound");
        let folder = work.join("sound");
        let checkout = Checkout::around(&root.join("crates/sdk"))?;
        checkout.sound(&self.fit(Some(PAGE), stage)?, &work, &folder)?;
        Ok(folder)
    }

    /// Where the engine a game names has its source.
    pub(crate) fn engine_source(&self) -> Result<Option<Checkout>> {
        let engine = source::resolved_thrum(self.metadata, self.game)?;
        if engine["name"] != source::GAME_CRATE {
            return Ok(None);
        }
        let manifest = Path::new(engine["manifest_path"].as_str().unwrap_or_default());
        let package = manifest.parent().unwrap_or(manifest);
        Ok(Some(Checkout::around(package)?))
    }

    /// The compiler's name for this computer.
    pub(crate) fn host(&self) -> Result<String> {
        let says = self.compiler_says()?;
        let host = says.lines().find_map(|line| line.strip_prefix("host: "));
        Ok(host.ok_or("the compiler did not name its host")?.to_owned())
    }

    /// What the compiler says about itself, asked once for each compiler.
    fn compiler_says(&self) -> Result<String> {
        static SAID: Mutex<BTreeMap<Vec<u8>, String>> = Mutex::new(BTreeMap::new());
        let key = compiler_identity(self);
        let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(says) = said.get(&key) {
            return Ok(says.clone());
        }
        let says = set::identity(&self.compiler)?;
        said.insert(key, says.clone());
        Ok(says)
    }
}

/// Make a file that every game uses, unless it is there. `make` writes it at the path it is given.
pub(crate) fn once(file: &Path, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if file.is_file() {
        return Ok(());
    }
    let folder = file.parent().ok_or("a shared file has no folder")?;
    fs::create_dir_all(folder)?;
    // Another game may be making the same one.
    let lock = File::create(folder.join("lock"))?;
    lock.lock()?;
    if !file.is_file() {
        let staged = file.with_extension("new");
        make(&staged)?;
        fs::rename(staged, file)?;
    }
    Ok(())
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

#[cfg(test)]
mod tests;
