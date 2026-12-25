//! The compiled engine that a game's builds use.
//!
//! A [set] is made once for every game on the computer. A plain `cargo build` finds it through the
//! SDK's build script. The tool finds it by the same code and answers Cargo in the script's place, so
//! Cargo compiles the game and nothing else, and macOS has no new script to scan.
//!
//! On a Mac the set also gets the library and the program that a running game reloads into. Both are
//! linked from its crates, once.

// Compiled into other programs too, with nothing but Rust's own library, and they name their files themselves.
#[expect(clippy::disallowed_methods, reason = "it has no `crate::fs`")]
mod fetch;
#[expect(clippy::disallowed_methods, reason = "it has no `crate::fs`")]
mod objects;
pub(crate) mod parts;
#[expect(clippy::disallowed_methods, reason = "it has no `crate::fs`")]
pub(crate) mod release;
#[expect(clippy::disallowed_methods, reason = "it has no `crate::fs`")]
mod set;

use crate::fs::{self, Run as _};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, PoisonError},
};

use crate::{Result, refusal::Refusal, rules::Cargo, source, stages};

pub(crate) use objects::remove_old as remove_old_objects;
pub use set::compile_one;
pub(crate) use set::{Checkout, Fit, Set, Stage};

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
    /// Variables that say where the compiled engine is kept, and whether it is compiled here.
    places: Vec<(OsString, OsString)>,
    /// The program that started this one, which starts the tool of whichever version a game names.
    launcher: Option<PathBuf>,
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
            places: ["THRUM_HOME", "HOME", "USERPROFILE", set::BUILD]
                .into_iter()
                .filter_map(|name| Some((name.into(), var(name)?)))
                .collect(),
            launcher: var("THRUM_LAUNCHER").map(PathBuf::from),
        }
    }

    /// The program to start for another run of this tool.
    pub(crate) fn started_as(&self) -> Result<PathBuf> {
        let launcher = self.launcher.clone().map(Ok);
        Ok(launcher.unwrap_or_else(std::env::current_exe)?)
    }

    /// The folder of everything that serves every game: `THRUM_HOME`, or `.thrum` in the person's.
    pub(crate) fn home(&self) -> Result<PathBuf> {
        Ok(release::home(|name| self.place(name).cloned())?)
    }

    /// Whether somebody asked for a released engine to be compiled on this computer.
    pub(crate) fn compiles_here(&self) -> bool {
        self.place(set::BUILD)
            .is_some_and(|asked| asked == "source")
    }

    fn place(&self, name: &str) -> Option<&OsString> {
        let mut places = self.places.iter();
        let place = places.find(|(place, _)| place == name);
        place.map(|(_, value)| value)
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
            self.configurations(directory).find_map(|(file, text)| {
                let name = set::setting(&text, "build", "rustc-wrapper")?;
                Some(if name.contains('/') && Path::new(&name).is_relative() {
                    // It starts from the folder that holds `.cargo`.
                    file.ancestors().nth(2)?.join(name).into()
                } else {
                    name.into()
                })
            })
        })
    }

    fn configurations(&self, directory: &Path) -> impl Iterator<Item = (PathBuf, String)> {
        set::configurations(directory, self.cargo_home.as_deref())
    }

    /// Whether a panic ends a game in `workspace` instead of unwinding.
    fn aborts(&self, workspace: &Path, profile: &str) -> bool {
        let settings = set::settings(workspace, self.cargo_home.as_deref());
        set::aborts(&settings, profile, |name| self.flag(name))
    }

    fn flag(&self, name: &str) -> Option<OsString> {
        let mut flags = self.flags.iter();
        let (_, value) = flags.find(|(flag, _)| flag == name)?;
        Some(value.clone())
    }

    /// Have the release build of a page's program optimised as one, where the maker of the game in
    /// `workspace` has not chosen otherwise. Its engine is compiled ahead of it, in crates that are
    /// each optimised alone.
    pub(crate) fn as_one(&self, build: &mut Command, workspace: &Path) {
        let settings = set::settings(workspace, self.cargo_home.as_deref());
        for (key, value) in [("lto", "fat"), ("codegen-units", "1")] {
            if set::chosen(&settings, "release", key, |name| self.flag(name)).is_none() {
                build.env(set::profile_variable("release", key), value);
            }
        }
    }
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

pub(crate) use set::PAGE_FLAG;
/// The target of a page in Chrome.
pub(crate) const PAGE: &str = "wasm32-unknown-unknown";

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
        if stage == Stage::Making {
            // The tool loads a game into programs of its own, and says why one stopped.
            command.args(["--config", "profile.dev.panic=\"unwind\""]);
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
            .run_and_read()?;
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
        stages::time("engine_ms", || {
            parts::arrive(&checkout, &fit)?;
            Ok(Some(checkout.set(&fit)?))
        })
    }

    /// The engine that a game in development on this computer had last, without compiling anything.
    pub(crate) fn engine_here(&self) -> Result<Option<Set>> {
        let Some(checkout) = self.engine_source()? else {
            return Ok(None);
        };
        Ok(checkout.latest(&self.fit(None, Stage::Making)?))
    }

    /// What the engine has to agree with a build of this game about.
    pub(crate) fn fit(&self, target: Option<&str>, stage: Stage) -> Result<Fit> {
        let workspace = self.metadata["workspace_root"].as_str().unwrap_or("/");
        let beside = Path::new(&self.compiler).with_file_name("cargo");
        Ok(Fit {
            target: target.map_or_else(|| self.host(), |target| Ok(target.to_owned()))?,
            stage,
            abort: stage != Stage::Making && self.engine.aborts(Path::new(workspace), "release"),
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
            here: self.engine.compiles_here(),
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
        let checkout = Checkout::around(&root.join("crates/sdk"), &self.engine.home()?)?;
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
        Ok(Some(Checkout::around(package, &self.engine.home()?)?))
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

/// Start this tool again behind the command, to do what nobody has to wait for. It goes on when the
/// terminal is closed or the command is stopped.
pub(crate) fn behind(tool: &Path, words: &[&str], folder: &Path) -> Result<()> {
    let mut command = Command::new(tool);
    command
        .args(words)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    command.start()?;
    Ok(())
}

/// Make a file that every game uses, unless it is there. `make` writes it at the path it is given.
pub(crate) fn once(file: &Path, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if file.is_file() {
        return Ok(());
    }
    let folder = file.parent().ok_or("a shared file has no folder")?;
    fs::create_dir_all(folder)?;
    // Another game may be making the same one.
    let lock = fs::create(folder.join("lock"))?;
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
    let file = fs::canonicalize(&file).unwrap_or(file);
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
            .run_and_read()
    {
        identity.extend(version.stdout);
    }
    identity
}

#[cfg(test)]
mod tests;
