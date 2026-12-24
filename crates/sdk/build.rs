//! Tell Cargo where the compiled engine is. Cargo hands that on to the game's own compile, tests
//! and link.

mod engine;

use std::{
    env::{var, var_os},
    path::Path,
    process::ExitCode,
};

use engine::{CONTENTS, Checkout, Fit, NEXT_WRAPPER, Result, Set, Stage};

fn main() -> ExitCode {
    // The engine's own build runs this program in place of the compiler.
    if let Some(done) = engine::compile_one() {
        return done;
    }
    match set() {
        Ok(set) => {
            give(&set);
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// The engine that fits the build Cargo describes to this script.
fn set() -> Result<Set> {
    let said = |name: &str| var(name).map_err(|_| format!("Cargo did not set {name}"));
    let compiler = var_os("RUSTC").ok_or("Cargo did not set RUSTC")?;
    let fit = Fit {
        target: said("TARGET")?,
        // `thrum export --web` knows when a game has 2D scenes alone, and answers in this script's place.
        stage: if said("PROFILE")? == "release" {
            Stage::Shipping
        } else {
            Stage::Making
        },
        abort: said("CARGO_CFG_PANIC")? == "abort",
        identity: engine::identity(&compiler)?,
        compiler,
        cargo: said("CARGO")?.into(),
        // The tool puts a program of its own in the wrapper's place, and names it here.
        wrapper: var_os(NEXT_WRAPPER).or_else(|| var_os("RUSTC_WRAPPER")),
        home: engine::home(|name| var_os(name))?,
        shows: false,
    };
    Checkout::around(Path::new(&said("CARGO_MANIFEST_DIR")?))?.set(&fit)
}

fn give(set: &Set) {
    for search in set.searches() {
        println!("cargo::rustc-link-search={search}");
    }
    // sccache does not look into those folders, so a changed engine has to change a flag too.
    println!("cargo::rustc-check-cfg=cfg(thrum_set, values(any()))");
    println!("cargo::rustc-cfg=thrum_set=\"{}\"", set.mark);
    println!("cargo::rerun-if-env-changed=THRUM_HOME");
    let contents = set.folder.join(CONTENTS);
    println!("cargo::rerun-if-changed={}", contents.display());
    for source in set.lines("source") {
        println!("cargo::rerun-if-changed={source}");
    }
}
