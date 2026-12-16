//! Package-local source fingerprints for the simulation build. Build scripts
//! run this on the host. The generated value is identical across targets.

#[cfg(feature = "rules")]
pub mod rules;

use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

/// Write the calling package's `THRUM_SIMULATION_BUILD` rustc environment value.
/// Paths are relative to its Cargo manifest and name only shipped sources.
/// Conventional `tests/` modules and `tests.rs` are skipped.
///
/// # Panics
/// Cargo's build environment, compiler, or the declared sources are unavailable.
#[expect(clippy::print_stdout, reason = "Cargo build script instructions")]
pub fn emit(inputs: &[&str], exclude: &[&str]) {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    let mut files = Vec::new();
    for input in inputs {
        println!("cargo:rerun-if-changed={input}");
        collect(&root, Path::new(input), exclude, &mut files).expect("simulation build inputs");
    }
    files.sort_unstable();
    let mut hash = Sha256::new();
    field(&mut hash, b"thrum-simulation-build-v1");
    field(
        &mut hash,
        env::var("CARGO_PKG_NAME")
            .expect("Cargo package name")
            .as_bytes(),
    );
    field(
        &mut hash,
        env::var("CARGO_PKG_VERSION")
            .expect("Cargo package version")
            .as_bytes(),
    );
    compiler(&mut hash);
    for file in files {
        let path = file.to_str().expect("UTF-8 source name");
        field(
            &mut hash,
            path.replace(std::path::MAIN_SEPARATOR, "/").as_bytes(),
        );
        field(
            &mut hash,
            &fs::read(root.join(file)).expect("simulation source"),
        );
    }
    println!(
        "cargo:rustc-env=THRUM_SIMULATION_BUILD={:x}",
        hash.finalize()
    );
}

#[expect(clippy::print_stdout, reason = "Cargo build script instruction")]
fn compiler(hash: &mut Sha256) {
    println!("cargo:rerun-if-env-changed=RUSTC");
    let output = Command::new(env::var_os("RUSTC").expect("Cargo rustc"))
        .arg("--version")
        .arg("--verbose")
        .output()
        .expect("query simulation toolchain");
    assert!(output.status.success(), "rustc --version --verbose failed");
    let version = std::str::from_utf8(&output.stdout).expect("UTF-8 rustc version");
    for key in ["release:", "commit-hash:", "LLVM version:"] {
        // Do not hash the host triple, compiler location, or version banner
        // (which distributors can brand differently).
        let value = version.lines().find_map(|line| line.strip_prefix(key));
        field(hash, value.unwrap_or_default().trim().as_bytes());
    }
}

fn collect(root: &Path, path: &Path, exclude: &[&str], files: &mut Vec<PathBuf>) -> io::Result<()> {
    if path
        .file_name()
        .is_some_and(|name| name == "tests" || name == "tests.rs")
        || exclude.iter().any(|entry| path == Path::new(entry))
    {
        return Ok(());
    }
    let full = root.join(path);
    if full.is_dir() {
        for entry in fs::read_dir(full)? {
            collect(root, &path.join(entry?.file_name()), exclude, files)?;
        }
    } else {
        files.push(path.to_owned());
    }
    Ok(())
}

fn field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}
