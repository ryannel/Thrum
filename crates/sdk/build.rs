//! Tell Cargo where the compiled engine is. Cargo hands that on to the game's own compile, tests
//! and link.

mod engine;
mod objects;
mod release;

use std::{
    env::{var, var_os},
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use engine::{BUILD, CONTENTS, Checkout, Fit, NEXT_WRAPPER, Set, Stage};
use release::Result;

fn main() -> ExitCode {
    // The engine's own build runs this program in place of the compiler.
    if let Some(done) = engine::compile_one() {
        return done;
    }
    match find() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn said(name: &str) -> Result<String> {
    var(name).map_err(|_| format!("Cargo did not set {name}"))
}

/// Find the engine that fits the build Cargo describes to this script, and say where it is.
fn find() -> Result<()> {
    let compiler = var_os("RUSTC").ok_or("Cargo did not set RUSTC")?;
    let out = PathBuf::from(said("OUT_DIR")?);
    let game = Game::with(&out)?;
    let fit = Fit {
        target: said("TARGET")?,
        // `thrum export --web` knows when a game has 2D scenes alone, and answers in this script's place.
        stage: if said("PROFILE")? == "release" {
            Stage::Shipping
        } else {
            Stage::Making
        },
        abort: game.aborts(),
        identity: engine::identity(&compiler)?,
        compiler,
        cargo: said("CARGO")?.into(),
        // The tool puts a program of its own in the wrapper's place, and names it here.
        wrapper: var_os(NEXT_WRAPPER).or_else(|| var_os("RUSTC_WRAPPER")),
        home: release::home(|name| var_os(name))?,
        shows: false,
        here: var(BUILD).is_ok_and(|asked| asked == "source"),
    };
    println!("cargo::rerun-if-env-changed=THRUM_HOME");
    println!("cargo::rerun-if-env-changed={BUILD}");
    let checkout = Checkout::around(Path::new(&said("CARGO_MANIFEST_DIR")?), &fit.home)?;
    let mut sets = vec![checkout.set(&fit)?];
    if fit.aborts() && !fit.ships() {
        // Cargo's tests unwind whatever the profile says, and every other game uses this one.
        let unwinds = Fit {
            abort: false,
            ..fit.clone()
        };
        name_apart(&sets[0], &fit, &out)?;
        println!("cargo::rustc-link-search={}", out.display());
        println!("cargo::rustc-cfg=thrum_both");
        sets.insert(0, checkout.set(&unwinds)?);
    } else if !fit.for_a_page() {
        game.comes_with(fit.aborts());
    }
    for (at, set) in sets.iter().enumerate() {
        let [front, deps] = set.searches();
        if at == 0 {
            println!("cargo::rustc-link-search={front}");
        }
        println!("cargo::rustc-link-search={deps}");
        println!(
            "cargo::rerun-if-changed={}",
            set.folder.join(CONTENTS).display()
        );
        for source in set.lines("source") {
            println!("cargo::rerun-if-changed={source}");
        }
    }
    // sccache does not look into those folders, so a changed engine has to change a flag too.
    let marks: Vec<_> = sets.iter().map(|set| &*set.mark).collect();
    println!("cargo::rustc-cfg=thrum_set=\"{}\"", marks.join("-"));
    Ok(())
}

/// The game's build, as far as this script can see it. Cargo tells a build script neither which
/// package it is for nor how that one's profile ends a panic.
struct Game {
    profile: String,
    settings: Vec<(PathBuf, String)>,
}

impl Game {
    /// The game that `out`, a folder for this script's files, belongs to.
    fn with(out: &Path) -> Result<Self> {
        // It lies in `<target>/<profile>/build`.
        let mut folders = out.ancestors();
        let _build = folders.find(|folder| folder.ends_with("build"));
        let named = folders
            .next()
            .and_then(|folder| folder.file_name()?.to_str());
        let profile = match named {
            Some("debug") => "dev".to_owned(),
            Some(name) => name.to_owned(),
            None => said("PROFILE")?,
        };
        // Cargo keeps its files in the game's folder unless it is told otherwise. Then a shell still
        // says where Cargo was started.
        let workspace = workspace(out).or_else(|| {
            println!("cargo::rerun-if-env-changed=PWD");
            workspace(Path::new(&var_os("PWD")?))
        });
        let cargo_home = engine::cargo_home();
        let workspace = workspace.unwrap_or(PathBuf::from("/"));
        Ok(Self {
            profile,
            settings: engine::settings(&workspace, cargo_home.as_deref()),
        })
    }

    /// Whether a panic ends it, as its files and variables say.
    fn aborts(&self) -> bool {
        let variable = engine::profile_variable(&self.profile, "panic");
        println!("cargo::rerun-if-env-changed={variable}");
        for (file, _) in &self.settings {
            println!("cargo::rerun-if-changed={}", file.display());
        }
        // Only a flag of the compiler shows here.
        var("CARGO_CFG_PANIC").is_ok_and(|panic| panic == "abort")
            || engine::aborts(&self.settings, &self.profile, |name| var_os(name))
    }

    /// Have the build stop if it ends a panic the other way after all, which only the compiler knows.
    /// It would not link with the engine it was given.
    fn comes_with(&self, abort: bool) {
        let variable = engine::profile_variable(&self.profile, "panic");
        let last = self.settings.last();
        let manifest = last.filter(|(file, _)| file.ends_with("Cargo.toml"));
        let (lacks, why) = if abort {
            let why = "Cargo's tests unwind on a panic, and this game has the engine that ends on one, as its profile says. Put";
            ("unwind", why.to_owned())
        } else {
            let because = if let Some((file, _)) = manifest {
                format!(
                    "{} does not say so. Write it there, as panic = \"abort\" under [profile.{}], or put",
                    file.display(),
                    self.profile
                )
            } else {
                "the game's Cargo.toml is neither above its target folder nor above the one Cargo was started in. Start Cargo in the game's folder, or put".to_owned()
            };
            let why = "a panic ends this game, and it has the engine that unwinds, because";
            ("abort", format!("{why} {because}"))
        };
        println!("cargo::rustc-cfg=thrum_lacks=\"{lacks}\"");
        println!(
            "cargo::rustc-env=THRUM_LACKS={why} {variable}={lacks} in front of the same command"
        );
    }
}

/// The nearest workspace around a folder whose lock file names this crate.
fn workspace(folder: &Path) -> Option<PathBuf> {
    let mut folders = folder.ancestors();
    let found = folders.find(|folder| {
        let lock = fs::read_to_string(folder.join("Cargo.lock")).unwrap_or_default();
        lock.lines().any(|line| line == "name = \"thrum\"")
    });
    found.map(Path::to_owned)
}

/// Give the engine that ends on a panic a second name, for a build that has the other one too.
fn name_apart(set: &Set, fit: &Fit, out: &Path) -> Result<()> {
    let source = out.join("thrum_engine_abort.rs");
    fs::write(
        &source,
        "extern crate thrum_engine;\npub use thrum_engine::*;\n",
    )
    .map_err(|why| format!("could not write {}: {why}", source.display()))?;
    let mut compiler = Command::new(&fit.compiler);
    compiler
        .args(["--crate-type=rlib", "--edition=2024", "-Cpanic=abort"])
        .args(["--target", &fit.target, "--out-dir"])
        .args([out, &source]);
    for search in set.searches() {
        compiler.args(["-L", &search]);
    }
    let said = compiler.output().map_err(|why| why.to_string())?;
    if said.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&said.stderr).into_owned())
    }
}
