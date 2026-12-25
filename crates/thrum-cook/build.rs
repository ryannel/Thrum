//! Record the resolved versions that contribute to the cooker's product bytes.

#![expect(clippy::disallowed_methods, reason = "what fails here stops the build")]

use std::{env, fs, path::PathBuf};

const LIBRARIES: &[&str] = &[
    "astcenc-rs",
    "astcenc-sys",
    "glam",
    "gltf",
    "harfrust",
    "hound",
    "image",
    "intel_tex_2",
    "lewton",
    "meshopt",
    "ogg",
    "ron",
    "rubato",
    "serde_json",
    "skrifa",
    "unicode-normalization",
    "zeno",
];

fn main() {
    let package =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo package directory"));
    let lockfile = package
        .ancestors()
        .map(|dir| dir.join("Cargo.lock"))
        .find(|path| path.is_file())
        .expect("cooker needs its package or workspace Cargo.lock");
    println!("cargo:rerun-if-changed={}", lockfile.display());
    println!("cargo:rerun-if-changed=build.rs");
    let lock = fs::read_to_string(lockfile).expect("read Cargo.lock");
    let mut resolved = Vec::new();
    for name in LIBRARIES {
        let start = resolved.len();
        // Cargo writes the name and version as the first two fields of each package table.
        // Include all locked versions if the workspace resolves more than one for a library.
        for entry in lock.split("[[package]]").skip(1) {
            let mut lines = entry.trim_start().lines();
            if cargo_string(lines.next(), "name") == *name {
                resolved.push(format!("{name}={}", cargo_string(lines.next(), "version")));
            }
        }
        assert!(resolved.len() > start, "{name} missing from Cargo.lock");
    }
    resolved.sort_unstable();
    println!(
        "cargo:rustc-env=THRUM_COOK_LIBRARIES={}",
        resolved.join(" ")
    );
}

fn cargo_string<'a>(line: Option<&'a str>, field: &str) -> &'a str {
    let (key, value) = line
        .and_then(|line| line.split_once(" = "))
        .expect("Cargo.lock package field");
    assert_eq!(key, field, "Cargo.lock package field order");
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .expect("quoted Cargo.lock package field")
}
