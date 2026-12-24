//! Keep checkout tool identity separate from the packaged release's version.

#![expect(
    clippy::disallowed_methods,
    reason = "a build script has no crate::fs, and only the engine's own builders see it fail"
)]

use std::{fmt::Write as _, io, path::PathBuf, process::Command};

fn git(args: &[&str]) -> io::Result<String> {
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Embed the book of this commit: `llms.txt`, `llms-full.txt` and each chapter `llms.txt` lists,
/// in its order. `book` is a link to `docs/sdk`, which Cargo's package copies as files.
fn book() -> io::Result<()> {
    let folder = std::fs::canonicalize("book")?;
    println!("cargo:rerun-if-changed={}", folder.display());
    // A path as the string literal `include_str!` takes.
    let path = |name: &str| {
        let file = folder.join(name).display().to_string();
        println!("cargo:rerun-if-changed={file}");
        file
    };
    let index = std::fs::read_to_string(path("llms.txt"))?;
    let mut chapters = String::new();
    for line in index.lines() {
        // Each chapter's line is `- [Title](name.md): what it teaches`.
        let Some(link) = line
            .strip_prefix("- [")
            .and_then(|rest| rest.split_once("]("))
            .and_then(|(_, rest)| rest.split_once(".md)"))
            .map(|(name, _)| name)
        else {
            continue;
        };
        let file = path(&format!("{link}.md"));
        writeln!(chapters, "    ({link:?}, include_str!({file:?})),").map_err(io::Error::other)?;
    }
    let (index, full) = (path("llms.txt"), path("llms-full.txt"));
    let source = format!(
        "pub(crate) const INDEX: &str = include_str!({index:?});\n\
         pub(crate) const FULL: &str = include_str!({full:?});\n\
         pub(crate) const CHAPTERS: &[(&str, &str)] = &[\n{chapters}];\n",
    );
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or(io::Error::other("no OUT_DIR"))?);
    std::fs::write(out.join("book.rs"), source)
}

/// Embed what the maturity ledger says a maker can use: each capability's id, name, reach, how
/// far it is built and its note. `support/maturity.json` is a link to the ledger.
fn capabilities() -> io::Result<()> {
    let ledger = std::fs::canonicalize("support/maturity.json")?;
    println!("cargo:rerun-if-changed={}", ledger.display());
    let ledger: serde_json::Value = serde_json::from_slice(&std::fs::read(ledger)?)?;
    let mut rows = String::new();
    for row in ledger["capabilities"].as_array().into_iter().flatten() {
        let field = |name: &str| {
            row[name]
                .as_str()
                .ok_or_else(|| io::Error::other(format!("ledger row {} has no {name}", row["id"])))
        };
        writeln!(
            rows,
            "    Capability {{ id: {:?}, name: {:?}, reach: {:?}, built: {:?}, note: {:?} }},",
            field("id")?,
            field("name")?,
            field("reach")?,
            field("implementation")?,
            row["note"].as_str().unwrap_or_default(),
        )
        .map_err(io::Error::other)?;
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or(io::Error::other("no OUT_DIR"))?);
    std::fs::write(
        out.join("capabilities.rs"),
        format!("pub(crate) const CAPABILITIES: &[Capability] = &[\n{rows}];\n"),
    )
}

/// Embed what the games `thrum new` makes start from: the compiler `rust-toolchain.toml` names and the engine's
/// lockfile. `support/` has links to both, under names that rustup and Cargo do not read.
fn versions() -> io::Result<()> {
    let lockfile = std::fs::canonicalize("support/engine.lock")?;
    println!("cargo:rerun-if-changed={}", lockfile.display());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or(io::Error::other("no OUT_DIR"))?);
    std::fs::copy(lockfile, out.join("engine.lock"))?;
    let file = std::fs::canonicalize("support/compiler.toml")?;
    println!("cargo:rerun-if-changed={}", file.display());
    let text = std::fs::read_to_string(file)?;
    let version = text
        .lines()
        .find_map(|line| line.strip_prefix("channel = \"")?.strip_suffix('"'))
        .ok_or(io::Error::other("rust-toolchain.toml names no channel"))?;
    println!("cargo:rustc-env=THRUM_COMPILER={version}");
    Ok(())
}

fn main() -> io::Result<()> {
    book()?;
    capabilities()?;
    versions()?;
    // Cargo adds this file to the archive, never to the checkout. Do not
    // accidentally ask Git for the revision of the customer's own repository.
    let packaged = std::fs::read_to_string(".cargo_vcs_info.json").ok();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=support/sdk-package.txt");
    let sdk = include_str!("support/sdk-package.txt").trim();
    println!("cargo:rustc-env=THRUM_SDK_PACKAGE={sdk}");
    println!("cargo:rerun-if-env-changed=THRUM_SOURCE_URL");
    let source = std::env::var("THRUM_SOURCE_URL").ok();
    // A tool built in a checkout somebody works in makes games that use that checkout. Its revision
    // may be nowhere else, and it says nothing of an edit. Cargo marks the checkouts it makes itself.
    let root = std::fs::canonicalize("../..")?;
    let own = packaged.is_none() && source.is_none() && !root.join(".cargo-ok").is_file();
    let checkout = if own { root } else { PathBuf::new() };
    println!("cargo:rustc-env=THRUM_TOOL_CHECKOUT={}", checkout.display());
    let source = source.unwrap_or_else(|| "https://github.com/ryannel/Thrum.git".to_owned());
    let revision = if let Some(info) = packaged {
        println!("cargo:rerun-if-changed=.cargo_vcs_info.json");
        serde_json::from_str::<serde_json::Value>(&info)?["git"]["sha1"]
            .as_str()
            .ok_or(io::Error::other("Cargo package omitted its Git revision"))?
            .to_owned()
    } else {
        for name in ["HEAD", "packed-refs"] {
            let path = PathBuf::from(git(&["rev-parse", "--git-path", name])?);
            println!("cargo:rerun-if-changed={}", path.display());
        }
        if let Ok(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
            let path = git(&["rev-parse", "--git-path", &reference])?;
            println!("cargo:rerun-if-changed={path}");
        }
        git(&["rev-parse", "HEAD"])?
    };
    println!("cargo:rustc-env=THRUM_TOOL_SOURCE={source}");
    println!("cargo:rustc-env=THRUM_TOOL_REVISION={revision}");
    println!(
        "cargo:rustc-env=THRUM_TOOL_PACKAGED={}",
        if std::path::Path::new(".cargo_vcs_info.json").is_file() {
            "yes"
        } else {
            "no"
        }
    );
    Ok(())
}
