//! Record the source identity of the installed authoring tool.

use std::{fs, io, path::PathBuf, process::Command};

fn git(args: &[&str]) -> io::Result<String> {
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() -> io::Result<()> {
    const PROFILE: &str = "../../.config/sim2d-profile/clippy.toml";
    println!("cargo:rerun-if-changed={PROFILE}");
    let out =
        PathBuf::from(std::env::var_os("OUT_DIR").ok_or(io::Error::other("missing OUT_DIR"))?);
    fs::copy(PROFILE, out.join("portable-profile.toml"))?;
    for name in ["HEAD", "packed-refs"] {
        let path = PathBuf::from(git(&["rev-parse", "--git-path", name])?);
        println!("cargo:rerun-if-changed={}", path.display());
    }
    if let Ok(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
        let path = git(&["rev-parse", "--git-path", &reference])?;
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-env-changed=THRUM_SOURCE_URL");
    let source = std::env::var("THRUM_SOURCE_URL")
        .unwrap_or_else(|_| "https://github.com/ryannel/Thrum.git".to_owned());
    println!("cargo:rustc-env=THRUM_TOOL_SOURCE={source}");
    println!(
        "cargo:rustc-env=THRUM_TOOL_REVISION={}",
        git(&["rev-parse", "HEAD"])?
    );
    Ok(())
}
