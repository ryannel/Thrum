//! The engine as compiled crates, made once for every game on a computer.
//!
//! The engine is compiled with its own private copies of everything it uses, for one compiler, one
//! target and one kind of build. The result is a set: a folder of crates in the person's `~/.thrum`.
//! A set never changes. An edit in the engine's checkout makes another.
//!
//! The build script beside this file finds the set for a game's own Cargo. The `thrum` tool compiles
//! this file too, and finds the same set without waiting for a script to be compiled. So it uses
//! nothing but Rust's own library. A [release](super::release) brings its sets compiled.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher as _},
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::{Duration, SystemTime},
};

use super::release::{Release, Result, lines, say};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Compiler options for every crate of the engine's own build, separated by unit separators.
const OPTIONS: &str = "THRUM_ENGINE_OPTIONS";
/// The person's own compiler wrapper, for a program that stands in its place.
pub(crate) const NEXT_WRAPPER: &str = "THRUM_NEXT_WRAPPER";

/// What the disk is to have free. Below it, the engines of other checkouts and compilers go, the ones
/// used longest ago first.
const ROOM: u64 = 20 << 30;
/// An engine used so lately stays whatever the disk has free: compiling it again takes minutes, and those who
/// take turns would each delete another's.
const LATELY: Duration = Duration::from_hours(24);
const UNUSED: Duration = Duration::from_hours(14 * 24);

/// Compile one crate of the engine, when Cargo runs this program in place of the compiler.
///
/// Every crate gets a mark in its identity, so that the engine's `serde` and a game's are two crates
/// even at one version. Cargo's own flags would miss macro libraries once a target is named.
pub fn compile_one() -> Option<ExitCode> {
    let options = env::var(OPTIONS).ok()?;
    let mut arguments = env::args_os().skip(1);
    let compiler = arguments.next()?;
    let mut command = match env::var_os(NEXT_WRAPPER).filter(|wrapper| !wrapper.is_empty()) {
        Some(wrapper) => {
            let mut command = Command::new(wrapper);
            command.arg(&compiler);
            command
        }
        None => Command::new(&compiler),
    };
    let arguments: Vec<_> = arguments.collect();
    command.args(&arguments);
    // Cargo also asks the compiler about itself.
    if arguments.iter().any(|argument| argument == "--crate-name") {
        command.args(options.split('\x1f'));
    }
    Some(match command.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(why) => {
            say(format_args!("{}: {why}", compiler.display()));
            ExitCode::FAILURE
        }
    })
}

fn is(file: &str, extension: &str) -> bool {
    Path::new(file).extension() == Some(OsStr::new(extension))
}

/// Who a build is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Somebody who is making the game.
    Making,
    /// The people who will play it.
    Shipping,
    /// The people who will fetch it as a page, when the game has 2D scenes alone. The engine then leaves
    /// out what draws 3D ones, which they would fetch for nothing.
    ShippingFlat,
}

/// What a set of compiled crates has to agree with a build about.
#[derive(Clone)]
pub(crate) struct Fit {
    pub(crate) target: String,
    pub(crate) stage: Stage,
    /// A panic ends the program instead of unwinding.
    pub(crate) abort: bool,
    pub(crate) compiler: OsString,
    /// All the compiler says about itself, since crates fit no other, even of the same number.
    pub(crate) identity: String,
    /// The Cargo that belongs to the compiler.
    pub(crate) cargo: OsString,
    /// The person's own compiler wrapper, such as sccache.
    pub(crate) wrapper: Option<OsString>,
    /// Where sets are kept.
    pub(crate) home: PathBuf,
    /// Show what Cargo says while it compiles. A build script has nobody to show it to.
    pub(crate) shows: bool,
    /// The person asked for an engine that is not here to be compiled, with `THRUM_BUILD=source`.
    pub(crate) here: bool,
}

/// Asks for a released engine to be compiled here, when its value is `source`.
pub(crate) const BUILD: &str = "THRUM_BUILD";

impl Fit {
    /// The number of the compiler.
    fn rust(&self) -> &str {
        let mut lines = self.identity.lines();
        let release = lines.find_map(|line| line.strip_prefix("release: "));
        release.unwrap_or("rust")
    }

    /// What a set for it is called, on a computer and among the downloads.
    pub(crate) fn name(&self) -> String {
        let kind = match self.stage {
            Stage::Making => "dev",
            Stage::Shipping => "ship",
            Stage::ShippingFlat => "ship-flat",
        };
        let abort = if self.aborts() { "-abort" } else { "" };
        format!("{}-{kind}{abort}", self.target)
    }

    /// The folder Cargo compiles in. An engine without the 3D renderer has one to itself: the option that
    /// leaves it out goes to the compiler and not to Cargo, which would take a crate of one for the other's.
    pub(crate) fn work(&self) -> &'static str {
        match self.stage {
            Stage::Making | Stage::Shipping => "cargo",
            Stage::ShippingFlat => "cargo-flat",
        }
    }

    /// Compiled to be sent to players, rather than for a game that is being made.
    pub(crate) fn ships(&self) -> bool {
        self.stage != Stage::Making
    }

    /// Whether the engine has to be told. A page ends on every panic.
    pub(crate) fn aborts(&self) -> bool {
        self.abort && !self.for_a_page()
    }

    pub(crate) fn for_a_page(&self) -> bool {
        self.target.starts_with("wasm32")
    }

    /// The engine's own Cargo profile.
    fn profile(&self) -> &'static str {
        match (self.ships(), self.for_a_page()) {
            (true, _) => "game-ship",
            (false, true) => "game-dev-web",
            (false, false) => "game-dev",
        }
    }

    /// Everything the engine can do on this target. The linker leaves out what a game does not use.
    pub(crate) fn features(&self) -> String {
        let draws = ["apple-darwin", "apple-ios", "wasm32-unknown"];
        let mut features = vec!["multiplayer"];
        if draws.iter().any(|system| self.target.contains(system)) {
            features.extend(["play", "ui", "sound", "pinned-metal"]);
            // Only a 3D scene has weather.
            if self.stage != Stage::ShippingFlat {
                features.push("outdoors");
            }
        }
        if !self.ships() {
            features.push("dev");
        }
        features.join(",")
    }
}

/// How everything in a page is compiled: with the browser's SIMD, which each has had since 2023.
/// It is WebAssembly's fixed SIMD, whose results are the same on every machine, as a game's rules
/// need. `.cargo/config.toml` says the same for this repository's own pages.
pub(crate) const PAGE_FLAG: &str = "-Ctarget-feature=+simd128";

/// What a compiler says about itself.
pub(crate) fn identity(compiler: &OsStr) -> Result<String> {
    let said = Command::new(compiler).arg("-vV").output();
    match said {
        Ok(said) if said.status.success() => Ok(String::from_utf8_lossy(&said.stdout).into_owned()),
        Ok(said) => Err(String::from_utf8_lossy(&said.stderr).into_owned()),
        Err(why) => Err(format!("{}: {why}", compiler.display())),
    }
}

fn mark(of: &(impl Hash + ?Sized)) -> String {
    let mut hash = DefaultHasher::new();
    of.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

/// The person's Cargo folder.
pub(crate) fn cargo_home() -> Option<PathBuf> {
    let named = env::var_os("CARGO_HOME").map(PathBuf::from);
    named.or_else(|| Some(env::home_dir()?.join(".cargo")))
}

/// Cargo's configuration files that apply in `directory`, nearest first, each with its text.
pub(crate) fn configurations(
    directory: &Path,
    cargo_home: Option<&Path>,
) -> impl Iterator<Item = (PathBuf, String)> {
    let folders = directory.ancestors().map(|folder| folder.join(".cargo"));
    let folders: Vec<_> = folders.chain(cargo_home.map(Path::to_owned)).collect();
    folders.into_iter().filter_map(|folder| {
        ["config", "config.toml"].into_iter().find_map(|name| {
            let file = folder.join(name);
            Some((file.clone(), fs::read_to_string(file).ok()?))
        })
    })
}

/// A setting in a TOML file: `key` of `table`, each on a line of its own as people write them, or
/// in a table on one line. Its value is a string, a number or yes or no. Anything unusual reads as
/// absent.
pub(crate) fn setting(text: &str, table: &str, key: &str) -> Option<String> {
    fn read(line: &str, table: &str, wanted: &str) -> Option<String> {
        let (name, value) = line.split_once('=')?;
        let (name, value) = (format!("{table}{}", name.trim()), value.trim());
        if let Some(inside) = value.strip_prefix('{') {
            let mut parts = inside.trim_end_matches('}').split(',');
            return parts.find_map(|part| read(part, &format!("{name}."), wanted));
        }
        let value = match value.chars().next()? {
            quote @ ('"' | '\'') => value[1..].split(quote).next().unwrap_or_default(),
            bare if bare.is_ascii_alphanumeric() => value.split([' ', '#']).next()?,
            _ => return None,
        };
        (name == wanted).then(|| value.to_owned())
    }
    let (wanted, mut table) = (format!("{table}.{key}"), String::new());
    text.lines().map(str::trim).find_map(|line| {
        let Some(name) = line.strip_prefix('[') else {
            return read(line, &table, &wanted);
        };
        let name = name.split(']').next().unwrap_or_default();
        table = format!("{}.", name.trim());
        None
    })
}

/// The files that say how a game in `workspace` is built, the ones Cargo heeds first.
pub(crate) fn settings(workspace: &Path, cargo_home: Option<&Path>) -> Vec<(PathBuf, String)> {
    let manifest = workspace.join("Cargo.toml");
    let said = fs::read_to_string(&manifest).ok();
    let said = said.map(|text| (manifest, text));
    configurations(workspace, cargo_home).chain(said).collect()
}

/// Whether a panic ends a game instead of unwinding, as Cargo reads its `profile`.
pub(crate) fn aborts(
    settings: &[(PathBuf, String)],
    profile: &str,
    variable: impl Fn(&str) -> Option<OsString>,
) -> bool {
    chosen(settings, profile, "panic", variable).is_some_and(|said| said == "abort")
}

/// What a person chose for `key` of a `profile`, as Cargo reads it.
pub(crate) fn chosen(
    settings: &[(PathBuf, String)],
    profile: &str,
    key: &str,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Option<String> {
    let mut profile = profile.to_owned();
    loop {
        let named = variable(&profile_variable(&profile, key));
        let named = named.and_then(|value| value.into_string().ok());
        let table = format!("profile.{profile}");
        let mut texts = settings.iter().map(|(_, text)| text);
        if let Some(said) = named.or_else(|| texts.find_map(|text| setting(text, &table, key))) {
            return Some(said);
        }
        // A profile of the maker's own names the one it takes the rest from.
        let mut texts = settings.iter().map(|(_, text)| text);
        match texts.find_map(|text| setting(text, &table, "inherits")) {
            Some(parent) if parent != profile => profile = parent,
            _ => return None,
        }
    }
}

/// The variable that tells Cargo a profile's `key`.
pub(crate) fn profile_variable(profile: &str, key: &str) -> String {
    format!("CARGO_PROFILE_{profile}_{key}")
        .to_uppercase()
        .replace('-', "_")
}

/// The engine's source, in a checkout of its repository or as a release brought it.
pub(crate) struct Checkout {
    root: PathBuf,
    /// Cargo made it from a revision or it was released, and nobody edits it.
    fixed: bool,
    pub(crate) release: Option<Release>,
}

impl Checkout {
    /// The engine that belongs to a copy of this package. What is kept of a release is in `home`.
    pub(crate) fn around(package: &Path, home: &Path) -> Result<Self> {
        if let Some(release) = Release::of(package, home) {
            return Ok(Self {
                root: package.to_owned(),
                fixed: true,
                release: Some(release),
            });
        }
        let root = package.ancestors().nth(2).unwrap_or(package).to_owned();
        if !root.join("crates/thrum/Cargo.toml").is_file() {
            let root = root.display();
            return Err(format!("the engine's source is not in {root}"));
        }
        Ok(Self {
            fixed: root.join(".cargo-ok").is_file(),
            root,
            release: None,
        })
    }

    /// The folder of the source, which a release unpacks the first time.
    pub(crate) fn source(&self) -> Result<PathBuf> {
        match &self.release {
            Some(release) => release.source(&self.root),
            None => Ok(self.root.clone()),
        }
    }

    /// The folder of what is compiled here for a build. A checkout has one for each compiler, and one
    /// that is no longer used goes by itself.
    fn compiled(&self, fit: &Fit) -> PathBuf {
        let rust = fit.rust();
        if let Some(release) = &self.release {
            let both = mark(&fit.identity);
            return release.folder.join("built").join(format!("{rust}-{both}"));
        }
        let name = self.root.file_name().unwrap_or_default().display();
        let both = mark(&(&self.root, &fit.identity));
        let checkouts = fit.home.join("checkouts");
        checkouts.join(format!("{name}-{rust}-{both}"))
    }

    /// The set that is here for a build, whatever has changed in a checkout since it was made.
    pub(crate) fn latest(&self, fit: &Fit) -> Option<Set> {
        let name = fit.name();
        Set::latest(&self.compiled(fit).join(&name)).or_else(|| {
            let release = self.release.as_ref()?;
            let arrived = Set::latest(&release.folder.join("parts").join(&name));
            arrived.filter(|_| fits(release, fit))
        })
    }

    /// The set that fits: of a release the one that arrived or was compiled when somebody asked, and of
    /// a checkout one compiled as far as the source has changed since it was last made.
    pub(crate) fn set(&self, fit: &Fit) -> Result<Set> {
        let failed = |why: io::Error| format!("could not keep the compiled engine: {why}");
        let own = self.compiled(fit);
        let sets = own.join(fit.name());
        if let Some(set) = self.latest(fit).filter(Set::holds) {
            if self.release.is_none() {
                used(&own.join(SOURCE));
            }
            return Ok(set);
        }
        if let Some(release) = self.release.as_ref().filter(|_| !fit.here) {
            return Err(lacking(release, fit));
        }
        let root = self.source()?;
        fs::create_dir_all(&own).map_err(failed)?;
        fs::write(own.join(SOURCE), root.as_os_str().as_encoded_bytes()).map_err(failed)?;
        // A second game that asks meanwhile waits, and finds the set made.
        let lock = File::create(own.join("lock")).map_err(failed)?;
        lock.lock().map_err(failed)?;
        if let Some(set) = Set::latest(&sets).filter(Set::holds) {
            return Ok(set);
        }
        // What is saved from here on may not be in it.
        let started = SystemTime::now();
        let folder = own.join(fit.work());
        if let Ok(why) = fs::read_to_string(removed(&own)) {
            say(format_args!("thrum: {why}"));
            let _told = fs::remove_file(removed(&own));
        }
        if fit.shows {
            say(format_args!(
                "thrum: compiling the engine, once for every game on this computer"
            ));
        }
        let source = Self {
            root,
            fixed: self.fixed,
            release: None,
        };
        let set = source.compile(fit, &folder, &sets)?;
        set.made(started).map_err(failed)?;
        if self.fixed {
            // The set links the files it needs. Macro libraries serve the other targets.
            let _deleted = fs::remove_dir_all(folder.join(&fit.target).join(fit.profile()));
        }
        if self.release.is_none() {
            tidy(&fit.home.join("checkouts"), &own, &sets, &set, free);
        }
        Ok(set)
    }

    fn compile(&self, fit: &Fit, target: &Path, sets: &Path) -> Result<Set> {
        let failed = |why: io::Error| format!("could not read the engine's source: {why}");
        let mut crates = Crates::default();
        let library = [
            "build",
            "--package",
            "thrum-engine",
            "--lib",
            "--no-default-features",
        ];
        let features = fit.features();
        let options = ["--profile", fit.profile(), "--features", &features];
        let messages = self.cargo(fit, target, library.iter().chain(&options))?;
        super::objects::remove_old(&target.join(&fit.target).join(fit.profile()));
        crates.read(&messages, &target.join(&fit.target));
        let front = crates
            .engine()
            .ok_or("Cargo did not report the engine's library")?;
        let mut sound = None;
        if fit.for_a_page() {
            let folder = target.join("sound");
            self.sound(fit, target, &folder)?;
            sound = Some(folder);
        }
        let mut about = Vec::new();
        if !fit.ships() && !fit.for_a_page() {
            about = self.own_crates(fit, &messages)?;
        }
        for input in self.inputs(&crates.packages).map_err(failed)? {
            about.push(format!("source {}", input.display()));
        }
        let set = Set::make(sets, &front, &crates, sound.as_deref(), &about);
        set.map_err(|why| {
            let sets = sets.display();
            format!("could not put the compiled engine in {sets}: {why}")
        })
    }

    /// What an editor needs to read the engine, a line for each of its own crates: the name, the edition,
    /// the first source file, the features and the others of these crates it uses.
    fn own_crates(&self, fit: &Fit, messages: &str) -> Result<Vec<String>> {
        // Cargo names files by where a folder is, and a person's path to it may lead through links.
        let root = fs::canonicalize(&self.root);
        let root = root.unwrap_or_else(|_| self.root.clone());
        let mut sources = BTreeMap::new();
        for line in messages.lines().filter(|line| line.starts_with(ARTIFACT)) {
            let say = |key| value(line, key).unwrap_or_default();
            let source = PathBuf::from(say("src_path"));
            // The changed crates of other people are in the checkout too.
            if let Ok(source) = source.strip_prefix(&root)
                && !source.starts_with("vendor")
            {
                let source = source.display().to_string();
                sources.insert(say("name"), (say("edition"), source));
            }
        }
        // Cargo says what it made and not what uses what.
        let mut tree = self.command(fit)?;
        tree.args(["tree", "--locked", "--package", "thrum-engine"])
            .args(["--no-default-features", "--features", &fit.features()])
            .args(["--target", &fit.target, "--edges", "normal"])
            .args(["--prefix", "depth", "--format", "|{lib}|{f}|"]);
        let tree = output(&mut tree, &self.root)?;
        let mut crates: BTreeMap<&str, (&str, BTreeSet<&str>)> = BTreeMap::new();
        let mut above = Vec::new();
        for line in tree.lines() {
            let mut parts = line.split('|');
            let depth = parts.next().and_then(|depth| depth.parse().ok());
            let (Some(depth), Some(name), Some(features)) = (depth, parts.next(), parts.next())
            else {
                return Err(format!("Cargo said {line:?} of the engine's crates"));
            };
            above.truncate(depth);
            above.push(name);
            if !sources.contains_key(name) {
                continue;
            }
            // A crate below one of other people's is not one the engine's own source can name.
            let user = depth.checked_sub(1).and_then(|user| above.get(user));
            if let Some((_, uses)) = user.and_then(|user| crates.get_mut(user)) {
                uses.insert(name);
            }
            crates.entry(name).or_default().0 = features;
        }
        let lines = crates.into_iter().map(|(name, (features, uses))| {
            let (edition, source) = &sources[name];
            let uses: Vec<_> = uses.into_iter().collect();
            format!(
                "crate {name}|{edition}|{source}|{features}|{}",
                uses.join(",")
            )
        });
        Ok(lines.collect())
    }

    /// Put the module that mixes a page's sound in a folder, with the scripts that load it. It runs
    /// apart from the game, on the browser's sound thread. `target` is where Cargo compiles it.
    pub(crate) fn sound(&self, fit: &Fit, target: &Path, folder: &Path) -> Result<()> {
        let library = ["rustc", "--package", "thrum-audio", "--lib"];
        let options = ["--crate-type", "cdylib", "--features", "mix-module"];
        let profile = ["--profile", "game-ship"];
        let arguments = library.iter().chain(&options).chain(&profile);
        let messages = self.cargo(fit, target, arguments)?;
        let module = files(&messages).find(|file| is(file, "wasm"));
        let module = module.ok_or("Cargo did not report the sound mix")?;
        let copied = fs::create_dir_all(folder).and_then(|()| {
            fs::copy(module, folder.join("mix.wasm"))?;
            for script in ["audio.mjs", "port.mjs", "worklet.mjs"] {
                let from = self.root.join("crates/thrum-audio/web").join(script);
                fs::copy(from, folder.join(script))?;
            }
            Ok(())
        });
        copied.map_err(|why| format!("could not write {}: {why}", folder.display()))
    }

    /// The engine's own Cargo.
    fn command(&self, fit: &Fit) -> Result<Command> {
        let failed = |why: io::Error| format!("could not run the engine's own build: {why}");
        let mut cargo = Command::new(&fit.cargo);
        // What Cargo tells this script is about the game's build. The person's Cargo folder, proxy,
        // mirror and number of jobs stay.
        for (name, _) in env::vars_os() {
            let about_the_game = name.to_str().is_some_and(|name| {
                let families = [
                    "CARGO_MANIFEST_",
                    "CARGO_PKG_",
                    "CARGO_CFG_",
                    "CARGO_FEATURE_",
                ];
                families.iter().any(|family| name.starts_with(family))
                    || name.starts_with("CARGO_PROFILE_")
                    || name.ends_with("RUSTFLAGS")
                    || ABOUT_THE_GAME.contains(&name)
            });
            if about_the_game {
                cargo.env_remove(name);
            }
        }
        cargo
            .current_dir(&self.root)
            // Set, even to nothing, it also turns off what a configuration file says.
            .env(
                "CARGO_ENCODED_RUSTFLAGS",
                if fit.for_a_page() { PAGE_FLAG } else { "" },
            )
            .env("RUSTC", &fit.compiler)
            .env("RUSTC_WRAPPER", env::current_exe().map_err(failed)?)
            .env(NEXT_WRAPPER, fit.wrapper.clone().unwrap_or_default())
            .env(OPTIONS, self.options(fit).join("\x1f"));
        Ok(cargo)
    }

    /// Run the engine's own build, and return what it says it made.
    fn cargo<'a>(
        &self,
        fit: &Fit,
        folder: &Path,
        arguments: impl Iterator<Item = &'a &'a str>,
    ) -> Result<String> {
        let mut cargo = self.command(fit)?;
        cargo
            .args(arguments)
            .args(["--locked", "--target", &fit.target])
            .args(["--message-format", "json-render-diagnostics"])
            .arg("--target-dir")
            .arg(folder)
            .env("CARGO_BUILD_BUILD_DIR", folder);
        if self.fixed || fit.ships() {
            // Nobody will edit it and build it again.
            cargo.args(["--config", "build.incremental=false"]);
        }
        if fit.aborts() {
            let profile = format!("profile.{}.panic=\"abort\"", fit.profile());
            cargo.args(["--config", &profile]);
        }
        if fit.target.contains("apple-ios") {
            cargo.env("IPHONEOS_DEPLOYMENT_TARGET", "18.0");
        }
        if fit.ships() {
            let folders = self.folders(fit);
            let folders: Vec<_> = folders
                .iter()
                .map(|to| format!("-ffile-prefix-map={to}"))
                .collect();
            let name = format!("CFLAGS_{}", fit.target.replace('-', "_"));
            let own = env::var(&name).unwrap_or_default();
            cargo.env(name, format!("{own} {}", folders.join(" ")));
        }
        if fit.shows {
            cargo.stderr(Stdio::inherit());
        }
        output(&mut cargo, &self.root)
    }

    fn options(&self, fit: &Fit) -> Vec<String> {
        let mut options = vec![format!("-Cmetadata=thrum-{VERSION}")];
        if fit.stage == Stage::ShippingFlat {
            options.push("--cfg=thrum_flat".to_owned());
        }
        if fit.ships() {
            // A game that asks for link-time optimisation needs it, and Cargo does not say whether
            // this one does.
            options.push("-Cembed-bitcode=yes".to_owned());
            let folders = self.folders(fit);
            options.extend(folders.iter().map(|to| format!("--remap-path-prefix={to}")));
        }
        options
    }

    /// The folders a shipped game must not name, as `folder=name`. The last that fits counts.
    fn folders(&self, fit: &Fit) -> Vec<String> {
        let mut folders = Vec::new();
        // With Rust's source there, the compiler names that by where it is.
        let rust = Path::new(&fit.compiler).ancestors().nth(2);
        for (folder, name) in [
            (env::home_dir(), "home"),
            (rust.map(Path::to_owned), "rust"),
            (cargo_home(), "cargo"),
            (Some(self.root.clone()), "thrum"),
        ] {
            let Some(folder) = folder else { continue };
            let real = folder.canonicalize().ok().filter(|real| *real != folder);
            for folder in real.iter().chain([&folder]) {
                folders.push(format!("{}={name}", folder.display()));
            }
        }
        folders
    }
}

/// Whether what a release brings compiled fits a compiler, by all that the compiler says of itself.
pub(crate) fn fits(release: &Release, fit: &Fit) -> bool {
    lines(&release.says, "compiler").eq(fit.identity.lines())
}

/// Why a released engine is not there for a build, and what brings it.
fn lacking(release: &Release, fit: &Fit) -> String {
    let (version, rust, needs) = (release.version(), fit.rust(), release.line("rust"));
    let source = "THRUM_BUILD=source in front of the same command once, which compiles the engine here and takes a few minutes";
    if !fits(release, fit) {
        return format!(
            "no compiled engine for this Rust {rust}: {version} comes compiled for Rust {needs} from rustup. Run thrum in the game's folder, which brings that Rust, or put {source}"
        );
    }
    let name = fit.name();
    if !lines(&release.says, "part").any(|part| part.split(' ').next() == Some(&name)) {
        return format!("{version} does not come compiled as {name}. Put {source}");
    }
    format!(
        "the engine for {version} is not here. Run thrum get, which fetches it, or put {source}"
    )
}

/// What a run of the engine's own Cargo printed.
fn output(cargo: &mut Command, root: &Path) -> Result<String> {
    let output = cargo.stdin(Stdio::null()).output();
    let output = output.map_err(|why| format!("could not run the engine's own build: {why}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        let root = root.display();
        Err(format!("the engine in {root} did not compile\n{said}"))
    }
}

/// Variables that describe the game's build, beside the families [`Checkout::command`] names.
const ABOUT_THE_GAME: [&str; 17] = [
    "CARGO",
    "CARGO_MAKEFLAGS",
    "CARGO_PRIMARY_PACKAGE",
    "CARGO_TARGET_DIR",
    "CARGO_BUILD_TARGET",
    "CARGO_BUILD_TARGET_DIR",
    "CLIPPY_ARGS",
    "DEBUG",
    "HOST",
    "NUM_JOBS",
    "OPT_LEVEL",
    "OUT_DIR",
    "PROFILE",
    "RUSTC_LINKER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTDOC",
    "TARGET",
];

/// How Cargo's message about a crate it made begins.
const ARTIFACT: &str = "{\"reason\":\"compiler-artifact\"";

/// The compiled crates that Cargo reported.
#[derive(Default)]
struct Crates {
    /// Each file and the name it gets in a set. Cargo reports them in another order every time.
    libraries: BTreeSet<(PathBuf, String)>,
    /// The folders of the packages that are part of the checkout.
    packages: BTreeSet<PathBuf>,
}

/// The value of a key that holds text, in one of Cargo's messages.
fn value(line: &str, key: &str) -> Option<String> {
    let (_, rest) = line.split_once(&format!("\"{key}\":\""))?;
    text(rest).map(|(value, _)| value)
}

/// Read JSON text up to its closing quote, and return what follows it.
fn text(rest: &str) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut characters = rest.char_indices();
    loop {
        match characters.next()? {
            (at, '"') => return Some((value, &rest[at + 1..])),
            // Paths and names hold no other escapes than these.
            (_, '\\') => value.push(characters.next()?.1),
            (_, character) => value.push(character),
        }
    }
}

/// The files a build made, in the order Cargo names them.
fn files(messages: &str) -> impl Iterator<Item = String> {
    messages.lines().flat_map(|line| {
        let mut files = Vec::new();
        let Some((_, mut rest)) = line.split_once("\"filenames\":[") else {
            return files;
        };
        while let Some(inside) = rest.trim_start_matches(',').strip_prefix('"') {
            let Some((file, after)) = text(inside) else {
                break;
            };
            files.push(file);
            rest = after;
        }
        files
    })
}

impl Crates {
    /// Read what a build made in `compiled`, and the macro libraries, which run on this computer. What
    /// only build scripts and macros use is left out.
    fn read(&mut self, messages: &str, compiled: &Path) {
        for line in messages.lines() {
            if !line.starts_with(ARTIFACT) {
                continue;
            }
            let package = value(line, "package_id").unwrap_or_default();
            if package.starts_with("path+")
                && let Some(manifest) = value(line, "manifest_path")
                && let Some(folder) = Path::new(&manifest).parent()
            {
                self.packages.insert(folder.to_owned());
            }
            let macros = line.contains("\"kind\":[\"proc-macro\"]");
            let files = files(line).map(PathBuf::from);
            let files: Vec<_> = files
                .filter(|file| macros || file.starts_with(compiled))
                .collect();
            // Cargo names some libraries without the mark that the compiler looks for. The file with
            // a library's description always has it.
            let marked = files
                .iter()
                .find(|file| file.extension() == Some("rmeta".as_ref()));
            let marked = marked.and_then(|file| file.file_stem()?.to_str());
            for file in &files {
                let extension = file.extension().and_then(OsStr::to_str).unwrap_or_default();
                let own = file.file_stem().and_then(OsStr::to_str).unwrap_or_default();
                match extension {
                    "rlib" | "rmeta" => {
                        let name = format!("{}.{extension}", marked.unwrap_or(own));
                        self.libraries.insert((file.clone(), name));
                    }
                    "dylib" | "so" | "dll" => {
                        let name = format!("{own}.{extension}");
                        self.libraries.insert((file.clone(), name));
                    }
                    _ => {}
                }
            }
        }
    }

    /// The name of the engine's own library, without its extension.
    fn engine(&self) -> Option<String> {
        let mut names = self.libraries.iter().map(|(_, name)| name);
        names.find_map(|name| {
            let name = name.strip_suffix(".rmeta")?;
            name.starts_with("libthrum_engine-")
                .then(|| name.to_owned())
        })
    }
}

/// One compiled engine: `front` holds the crate a game reaches, and `deps` that crate again with all
/// those beneath it, because to the game it is a dependency of a dependency. Neither ever changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Set {
    pub(crate) folder: PathBuf,
    /// Its name, which stands for all that is in it.
    pub(crate) mark: String,
}

/// What a set says about itself, a line for each thing: a word and its value.
pub(crate) const CONTENTS: &str = "set.txt";
/// Its date says when the build that last gave this set began.
const MADE: &str = "made";

impl Set {
    /// Put a finished build in a folder named after what is in it. `about` is what the set will say of
    /// itself.
    fn make(
        sets: &Path,
        front: &str,
        crates: &Crates,
        sound: Option<&Path>,
        about: &[String],
    ) -> io::Result<Self> {
        let mut hash = DefaultHasher::new();
        for (file, name) in &crates.libraries {
            name.hash(&mut hash);
            if name.starts_with(front) && is(name, "rmeta") {
                // It names each crate beneath it by a mark of that crate's contents.
                fs::read(file)?.hash(&mut hash);
            } else {
                fs::metadata(file)?.len().hash(&mut hash);
            }
        }
        let mut sounds = Vec::new();
        for file in sound.map(fs::read_dir).transpose()?.into_iter().flatten() {
            sounds.push(file?.path());
        }
        sounds.sort();
        for file in &sounds {
            fs::read(file)?.hash(&mut hash);
        }
        let mark = format!("{:016x}", hash.finish());
        let set = Self {
            folder: sets.join(&mark),
            mark,
        };
        if set.folder.is_dir() {
            return Ok(set);
        }
        let staged = sets.join(format!(".{}", set.mark));
        let _left_over = fs::remove_dir_all(&staged);
        fs::create_dir_all(staged.join("front"))?;
        fs::create_dir_all(staged.join("deps"))?;
        for (file, name) in &crates.libraries {
            // A library holds its description too, and that is a third of the whole.
            if is(name, "rmeta") {
                continue;
            }
            link(file, &staged.join("deps").join(name))?;
            if name.starts_with(front) {
                link(file, &staged.join("front").join(name))?;
            }
        }
        for file in sounds {
            let folder = staged.join("sound");
            fs::create_dir_all(&folder)?;
            fs::copy(&file, folder.join(file.file_name().unwrap_or_default()))?;
        }
        let mut said = format!("engine {VERSION}\n").into_bytes();
        for line in about {
            writeln!(said, "{line}")?;
        }
        let contents = staged.join(CONTENTS);
        fs::write(&contents, said)?;
        // Cargo asks again at the next build if a file it was told of is newer than the last asking.
        File::options()
            .append(true)
            .open(contents)?
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_hours(24))?;
        fs::rename(staged, &set.folder)?;
        Ok(set)
    }

    /// The set made last, of those in a folder.
    fn latest(sets: &Path) -> Option<Self> {
        let folder = by_age(sets).pop()?;
        let mark = folder.file_name()?.to_str()?.to_owned();
        Some(Self { folder, mark })
    }

    fn made(&self, started: SystemTime) -> io::Result<()> {
        let made = File::create(self.folder.join(MADE))?;
        made.set_modified(started)
    }

    /// Whether nothing the set was compiled from has changed since.
    fn holds(&self) -> bool {
        let made = fs::metadata(self.folder.join(MADE)).and_then(|file| file.modified());
        made.is_ok_and(|made| {
            let mut sources = self.lines("source").into_iter();
            sources.all(|source| older(Path::new(&source), made))
        })
    }

    /// What the set says about itself under one word.
    pub(crate) fn lines(&self, word: &str) -> Vec<String> {
        let contents = fs::read_to_string(self.folder.join(CONTENTS)).unwrap_or_default();
        let lines = contents.lines().filter_map(|line| line.split_once(' '));
        lines
            .filter(|(first, _)| *first == word)
            .map(|(_, rest)| rest.to_owned())
            .collect()
    }

    /// The compiler's search paths: the engine for the game's one dependency to name, and what that
    /// leads to.
    pub(crate) fn searches(&self) -> [String; 2] {
        let folder = self.folder.display();
        [
            format!("crate={folder}/front"),
            format!("dependency={folder}/deps"),
        ]
    }
}

/// Whether a file, or everything in a folder, was last written before `then`.
fn older(path: &Path, then: SystemTime) -> bool {
    let Ok(data) = fs::metadata(path) else {
        return false;
    };
    data.modified().is_ok_and(|modified| modified < then)
        && (!data.is_dir()
            || fs::read_dir(path)
                .is_ok_and(|entries| entries.flatten().all(|entry| older(&entry.path(), then))))
}

impl Checkout {
    /// What a build of these packages reads, when somebody may edit it. A path that is not there
    /// would make Cargo ask at every build.
    fn inputs(&self, packages: &BTreeSet<PathBuf>) -> io::Result<Vec<PathBuf>> {
        if self.fixed {
            return Ok(Vec::new());
        }
        let own = ["Cargo.toml", "Cargo.lock", "crates/sdk"];
        let mut inputs: Vec<_> = own.iter().map(|name| self.root.join(name)).collect();
        for package in packages {
            for entry in fs::read_dir(package)? {
                let name = entry?.file_name();
                let beside = ["tests", "test-fixtures", "benches", "examples", "target"];
                let path = package.join(&name);
                // Another package's folder is an input only where that package is.
                if !beside.iter().any(|other| name == *other)
                    && !name.as_encoded_bytes().starts_with(b".")
                    && !path.join("Cargo.toml").is_file()
                {
                    inputs.push(path);
                }
            }
        }
        Ok(inputs)
    }
}

/// Holds where the checkout is, and its date says when a game last asked for its engine.
const SOURCE: &str = "source";

/// Say that a file was used, on another day than the one it says now.
fn used(file: &Path) {
    let said = fs::metadata(file).and_then(|file| file.modified());
    if said.is_ok_and(|said| said.elapsed().is_ok_and(|age| age > LATELY / 24)) {
        let file = File::options().append(true).open(file);
        let _dated = file.and_then(|file| file.set_modified(SystemTime::now()));
    }
}

/// The finished sets in a folder, the one used longest ago first.
fn by_age(sets: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(sets)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let folder = entry.ok()?.path();
            let hidden = folder.file_name()?.as_encoded_bytes().starts_with(b".");
            let made = fs::metadata(folder.join(MADE)).ok()?.modified().ok()?;
            (!hidden).then_some((made, folder))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, folder)| folder).collect()
}

/// Put a file in another folder without copying it, where the volume allows that.
pub(crate) fn link(from: &Path, to: &Path) -> io::Result<()> {
    if fs::hard_link(from, to).is_err() && !to.exists() {
        fs::copy(from, to)?;
    }
    Ok(())
}

/// Delete what nobody will ask for: old sets of the engine that was just compiled, and all that is
/// kept for another checkout or compiler and is unused for two weeks, or whose checkout is gone. When the
/// disk is short, what nobody used lately goes too. `free` says how much the disk has left.
pub(super) fn tidy(
    checkouts: &Path,
    own: &Path,
    sets: &Path,
    set: &Set,
    free: impl Fn(&Path) -> Option<u64>,
) {
    let mut old = by_age(sets);
    old.retain(|folder| *folder != set.folder);
    // Another game may still be compiling with the last one.
    old.pop();
    for folder in old {
        let _deleted = fs::remove_dir_all(folder);
    }
    let mut others: Vec<_> = fs::read_dir(checkouts)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let folder = entry.ok()?.path();
            let used = fs::metadata(folder.join(SOURCE)).ok()?.modified().ok()?;
            (folder != own).then_some((used, folder))
        })
        .collect();
    others.sort();
    for (used, folder) in others {
        let source = fs::read_to_string(folder.join(SOURCE)).unwrap_or_default();
        let idle = used.elapsed().unwrap_or_default();
        let days = idle.as_secs() / (24 * 60 * 60);
        let gone = !Path::new(&source).is_dir();
        let why = if gone {
            "that folder is gone".to_owned()
        } else if idle > UNUSED {
            format!("no game has used it for {days} days")
        } else if idle > LATELY
            && let Some(left) = free(checkouts).filter(|left| *left < ROOM)
        {
            let left = left >> 30;
            format!(
                "the disk has only {left} GiB free and no game has used it for {days} days or so"
            )
        } else {
            continue;
        };
        // One that is being compiled holds its lock.
        let lock = File::create(folder.join("lock"));
        if lock.is_ok_and(|lock| lock.try_lock().is_ok()) && fs::remove_dir_all(&folder).is_ok() {
            let what = format!("removed the engine compiled for {source}, as {why}");
            say(format_args!("thrum: {what}"));
            if !gone {
                // Whoever comes back to that checkout reads why it compiles again.
                let _told = fs::write(removed(&folder), what);
            }
        }
    }
}

/// Where it is said that the engine kept in a folder was removed, for whoever asks for it next.
fn removed(folder: &Path) -> PathBuf {
    folder.with_added_extension("removed")
}

/// How many bytes the disk that holds a folder has left.
fn free(folder: &Path) -> Option<u64> {
    let said = Command::new("df").arg("-Pk").arg(folder).output().ok()?;
    let said = String::from_utf8(said.stdout).ok()?;
    // Filesystem, 1024-blocks, Used, Available, Capacity, Mounted on.
    let line = said.lines().nth(1)?;
    let fields: Vec<_> = line.split_whitespace().collect();
    let used = fields.iter().position(|field| field.ends_with('%'))?;
    fields
        .get(used.checked_sub(1)?)?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}
