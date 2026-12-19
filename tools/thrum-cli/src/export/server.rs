//! `--server`: the game's windowless host built for Linux, written as the `host/` folder of
//! MATCH-HOSTING's operator's package. The program is `host/host`, which keeps the launch contract
//! with no arguments, and reads nothing outside its folder.
//!
//! On Linux it is built here. On a Mac it is built in a Linux container of the Rust release this
//! tool's compiler is, for the Mac's own architecture, Debian 12 like the package's image, with the
//! game's folder, its engine and Cargo's sources at their own paths, so the build sees what a
//! build on this Mac sees.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::{Value, json};

use super::Plan;
use crate::{ProcessEnvironment, Result, args::ExportTarget, rules::text, source};

pub(super) fn export(
    plan: &Plan<'_>,
    folder: &Path,
    environment: &ProcessEnvironment,
) -> Result<Value> {
    let binary = plan.binary()?.to_owned();
    let package = text(plan.cargo.game, "name")?;
    let host = folder.join("host");
    fs::create_dir_all(&host)?;
    let program = host.join("host");
    let platform = if std::env::consts::ARCH == "aarch64" {
        "linux/arm64"
    } else {
        "linux/amd64"
    };
    if cfg!(target_os = "linux") {
        let mut build = plan.cargo_build(ExportTarget::Server, None);
        build
            .args(["-p", package, "--bin", &binary])
            .env("THRUM_SDK_CONTENT_JSON", plan.content()?);
        let executable = plan.built(&mut build, "bin", None)?;
        fs::copy(executable, &program)?;
    } else {
        in_container(plan, package, &binary, platform, folder, environment)?;
        fs::rename(folder.join("built-host"), &program)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
    }
    // The windowless host draws nothing, so it reads no cooked store: its catalog, content and
    // rules' pass are compiled in, and `host/host` is the whole folder.
    Ok(json!({
        "platform": platform,
        "artifacts": {"host/host": fs::metadata(&program)?.len()},
    }))
}

/// Cargo's home in the official Rust images.
const CONTAINER_CARGO_HOME: &str = "/usr/local/cargo";

fn in_container(
    plan: &Plan<'_>,
    package: &str,
    binary: &str,
    platform: &str,
    folder: &Path,
    environment: &ProcessEnvironment,
) -> Result<()> {
    let ready = Command::new("docker")
        .args(["info", "--format", "{{.OSType}}"])
        .output();
    if !ready.is_ok_and(|output| output.status.success()) {
        return Err("thrum export --server builds the Linux host in a container on this Mac, and Docker is not running. Start Docker Desktop, then export again.".into());
    }
    let release = Command::new(&plan.cargo.compiler).arg("-V").output()?;
    let release = String::from_utf8(release.stdout)?;
    let release = release
        .split_whitespace()
        .nth(1)
        .ok_or("the compiler did not report its release")?;
    let image = format!("rust:{release}-bookworm");
    let cargo_home = environment
        .cargo_home
        .clone()
        .ok_or("thrum export --server needs Cargo's home folder")?;
    let directory = plan.cargo.directory.canonicalize()?;
    let mut mounts: Vec<PathBuf> = vec![directory.clone()];
    let sdk = source::resolved_thrum(plan.cargo.metadata, plan.cargo.game)?;
    if sdk["source"].is_null()
        && let Some(checkout) = Path::new(text(sdk, "manifest_path")?).ancestors().nth(3)
    {
        mounts.push(checkout.to_owned());
    }
    // An SDK fetched from a Git repository on this Mac is fetched from the same path inside.
    if let Some(repository) = sdk["source"]
        .as_str()
        .and_then(|source| source.strip_prefix("git+file://"))
        .and_then(|source| source.split(['?', '#']).next())
    {
        mounts.push(PathBuf::from(repository));
    }
    // The build's environment, given to the container by name: the catalog, content and rules'
    // pass the game compiles in, and the path rewrites. Never this Mac's compiler or PATH.
    let build = plan.cargo_build(ExportTarget::Server, None);
    let mut docker = Command::new("docker");
    docker.args(["run", "--rm", "--platform", platform]);
    for mount in &mounts {
        let mount = mount.canonicalize().unwrap_or_else(|_| mount.clone());
        let mount = mount.to_str().ok_or("a non-UTF-8 folder")?;
        docker.args(["--volume", &format!("{mount}:{mount}")]);
    }
    // Only Cargo's downloaded sources are shared, at the image's own Cargo home: this Mac's
    // Cargo settings (a compile cache's wrapper, linkers) mean nothing in the container.
    for source in ["registry", "git"] {
        let from = cargo_home.join(source);
        fs::create_dir_all(&from)?;
        // A shared registry may be a link to another Cargo home's.
        let from = from.canonicalize()?;
        let from = from.to_str().ok_or("a non-UTF-8 Cargo home")?;
        docker.args([
            "--volume",
            &format!("{from}:{CONTAINER_CARGO_HOME}/{source}"),
        ]);
    }
    let out = folder.to_str().ok_or("a non-UTF-8 export folder")?;
    // The Linux build keeps its own build folder in a volume of the container's, which is faster
    // than a folder shared with the Mac and never mixes with the Mac's builds.
    docker.args([
        "--volume",
        &format!("{out}:/export"),
        "--volume",
        "thrum-export-linux-target:/target",
        "--workdir",
        directory.to_str().ok_or("a non-UTF-8 game folder")?,
    ]);
    for (name, value) in build.get_envs() {
        if let (Some(name), Some(value)) = (name.to_str(), value)
            && !matches!(
                name,
                "RUSTC" | "PATH" | "CARGO_HOME" | "RUSTC_WRAPPER" | "RUSTUP_TOOLCHAIN"
            )
        {
            let value = if name == "CARGO_ENCODED_RUSTFLAGS" {
                // The container's Cargo home is rewritten as this Mac's is.
                let mut flags = value.to_os_string();
                flags.push(format!(
                    "\x1f--remap-path-prefix={CONTAINER_CARGO_HOME}=cargo"
                ));
                flags
            } else {
                value.to_os_string()
            };
            docker.env(name, value).args(["--env", name]);
        }
    }
    docker
        .env("THRUM_SDK_CONTENT_JSON", plan.content()?)
        .env("THRUM_EXPORT_BINARY", binary)
        // The image's own compiler, whatever release the game's toolchain file names.
        .env("RUSTUP_TOOLCHAIN", release)
        .args([
            "--env",
            "THRUM_SDK_CONTENT_JSON",
            "--env",
            "THRUM_EXPORT_BINARY",
            "--env",
            "RUSTUP_TOOLCHAIN",
            "--env",
            "CARGO_TARGET_DIR=/target",
            "--env",
            "CARGO_TERM_COLOR=never",
            &image,
            "sh",
            "-ec",
            "cargo \"$@\" >/dev/null && cp \"/target/release/$THRUM_EXPORT_BINARY\" /export/built-host",
            "cargo",
        ])
        .args(build.get_args())
        .args(["-p", package, "--bin", binary]);
    docker.stderr(std::process::Stdio::inherit());
    let output = docker.output()?;
    if !output.status.success() {
        return Err(format!(
            "the Linux host did not build in the container {image}; see Cargo's messages above"
        )
        .into());
    }
    Ok(())
}
