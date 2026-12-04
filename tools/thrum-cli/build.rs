//! Keep checkout tool identity separate from the packaged release's version.

use std::{io, path::PathBuf, process::Command};

fn git(args: &[&str]) -> io::Result<String> {
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() -> io::Result<()> {
    // Cargo adds this file to the archive, never to the checkout. Do not
    // accidentally ask Git for the revision of the customer's own repository.
    let packaged = std::fs::read_to_string(".cargo_vcs_info.json").ok();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=support/sdk-package.txt");
    let sdk = include_str!("support/sdk-package.txt").trim();
    println!("cargo:rustc-env=THRUM_SDK_PACKAGE={sdk}");
    println!("cargo:rerun-if-env-changed=THRUM_SOURCE_URL");
    let source = std::env::var("THRUM_SOURCE_URL")
        .unwrap_or_else(|_| "https://github.com/ryannel/Thrum.git".to_owned());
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
