//! Two-part macOS development build for live code reload inside a persistent AppKit process.
//!
//! Part 1 is the shared engine library (`libthrum-*.dylib`) and a cached host executable
//! (`host-<fingerprint>`) that opens the AppKit window and device once.
//! Part 2 is a small game dynamic library (`game-gen<N>.dylib`) linked against that shared
//! engine library on each save and loaded into the running host process via `dlopen`.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{
    Result,
    rules::{Cargo, has_kind, probe::messages, text},
    source,
};

use super::{Session, changes::Edition};

const WRAPPER_SCRIPT: &str = r#"#!/bin/sh
RUSTC="$1"
shift
crate=""
prev=""
has_lib=0
for arg in "$@"; do
  if [ "$prev" = "--crate-name" ]; then
    crate="$arg"
  fi
  if [ "$prev" = "--crate-type" ] && { [ "$arg" = "lib" ] || [ "$arg" = "rlib" ]; }; then
    has_lib=1
  fi
  prev="$arg"
done
if [ "$crate" = "thrum" ] && [ "$has_lib" = "1" ]; then
  n=$#
  i=0
  prev=""
  while [ "$i" -lt "$n" ]; do
    arg="$1"
    shift
    i=$((i + 1))
    if [ "$prev" = "--extern" ]; then
      case "$arg" in
        *=*.rmeta)
          rlib="${arg%.rmeta}.rlib"
          path="${rlib#*=}"
          if [ -f "$path" ]; then
            arg="$rlib"
          fi
          ;;
      esac
    fi
    set -- "$@" "$arg"
    prev="$arg"
  done
  exec "$RUSTC" "$@" --crate-type dylib -C prefer-dynamic
fi
exec "$RUSTC" "$@"
"#;

pub(super) struct MacParts {
    pub(super) host: PathBuf,
    pub(super) game_dylib: PathBuf,
    pub(super) units: Vec<String>,
}

pub(super) fn supported(cargo: &Cargo<'_>) -> bool {
    cfg!(target_os = "macos")
        && cargo.game["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
}

/// The host is bound to the engine library Cargo actually selected, the
/// resolved graph, features and compiler. A change requires a new process.
fn engine_fingerprint(cargo: &Cargo<'_>, compiler: &[u8], library: &Path) -> Result<String> {
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let sdk_id = text(sdk, "id")?;
    let mut nodes: BTreeMap<&str, (&serde_json::Value, Vec<&str>)> = BTreeMap::new();
    for node in cargo.metadata["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(id) = node["id"].as_str() {
            let deps = node["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            nodes.insert(id, (node, deps));
        }
    }
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(sdk_id);
    while let Some(id) = queue.pop_front() {
        if !visited.insert(id) {
            continue;
        }
        if let Some((_, deps)) = nodes.get(id) {
            for dep in deps {
                queue.push_back(dep);
            }
        }
    }
    let mut summary = String::new();
    summary.push_str(&String::from_utf8_lossy(compiler));
    summary.push('\n');
    summary.push_str(&library.to_string_lossy());
    summary.push('\n');
    for id in visited {
        summary.push_str(id);
        summary.push(':');
        if let Some((node, _)) = nodes.get(id) {
            let mut features: Vec<&str> = node["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            features.sort_unstable();
            summary.push_str(&features.join(","));
        }
        summary.push('\n');
    }
    // Simple 128-bit FNV-1a hash for compact deterministic fingerprint.
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in summary.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    Ok(format!("{hash:032x}"))
}

pub(super) fn build_parts(
    cargo: &Cargo<'_>,
    session: &Session,
    generation: u64,
    edition: &Edition,
) -> Result<MacParts> {
    super::profile::build(|tuned| compile(cargo, session, generation, edition, tuned))
}

pub(super) fn prebuild(cargo: &Cargo<'_>, edition: &Edition) -> Result<()> {
    super::profile::build(|tuned| {
        let mut build = library_build(cargo, edition, tuned)?;
        // Acknowledge the offer only on our own game build. The helper
        // still checks every first build inside the subsequent lease.
        build
            .command
            .env("THRUM_LEASE_BUILD_JOIN", std::process::id().to_string());
        messages(&mut build.command)?;
        Ok(())
    })
}

struct LibraryBuild {
    command: Command,
    target_dir: PathBuf,
    lib_name: String,
    // Keep a separate rules package locked from invalidation through
    // Cargo's build, including when a prebuild returns before linking.
    package: Option<fs::File>,
}

fn library_build(cargo: &Cargo<'_>, edition: &Edition, tuned: bool) -> Result<LibraryBuild> {
    let target_dir = Path::new(text(cargo.metadata, "target_directory")?).join("thrum-mac-reload");
    fs::create_dir_all(&target_dir)?;
    let wrapper = ensure_wrapper(&target_dir)?;

    let lib_target = cargo.game["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
        .ok_or("the game must declare a library target for Mac live code reload")?;
    let lib_name = text(lib_target, "name")?.replace('-', "_");
    let pkg_name = text(cargo.game, "name")?;

    let sdk_dep = cargo.game["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|dependency| source::is_sdk(&dependency["name"]) && dependency["kind"].is_null())
        .ok_or("the game must depend on thrum")?;
    let sdk_alias = sdk_dep["rename"].as_str().unwrap_or(text(sdk_dep, "name")?);

    let mut build = cargo.command("build");
    if tuned {
        super::profile::configure(cargo, &mut build, false);
    }
    cargo.assets.apply(&mut build);
    build
        .args([
            "--locked",
            "-p",
            pkg_name,
            "--lib",
            "--features",
            &format!("{sdk_alias}/dev"),
            "--message-format=json",
        ])
        .env("CARGO_BUILD_PIPELINING", "false")
        .env("RUSTC_WRAPPER", &wrapper);
    let package =
        super::package::Output::Mac.configure(cargo, Some(&edition.inputs), &mut build)?;
    crate::rules::warm::dev_inputs(cargo, &mut build, Some(&edition.inputs.game));
    Ok(LibraryBuild {
        command: build,
        target_dir,
        lib_name,
        package,
    })
}

fn compile(
    cargo: &Cargo<'_>,
    session: &Session,
    generation: u64,
    edition: &Edition,
    tuned: bool,
) -> Result<MacParts> {
    let LibraryBuild {
        command: mut build,
        target_dir,
        lib_name,
        package: _package,
    } = library_build(cargo, edition, tuned)?;
    // Both toolchain queries are independent of game compilation. Refresh
    // them on every save, outside the serial path to a loaded library.
    let (artifacts, compiler, sysroot_libdir) = std::thread::scope(|scope| -> Result<_> {
        let query = scope.spawn(|| {
            let version = Command::new(&cargo.compiler).arg("-vV").output()?;
            if !version.status.success() {
                return Err(std::io::Error::other("could not query rustc version"));
            }
            Ok((version.stdout, target_libdir(&cargo.compiler)?))
        });
        let artifacts = messages(&mut build);
        let (version, sysroot) = query
            .join()
            .map_err(|_| "compiler query did not finish")??;
        Ok((artifacts?, version, sysroot))
    })?;
    let units = crate::rules::warm::units(&artifacts);
    let sdk_pkg = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let sdk_id = text(sdk_pkg, "id")?;

    let mut links = BTreeSet::new();
    let mut game_rlib: Option<PathBuf> = None;
    let mut thrum_dylib: Option<PathBuf> = None;
    let mut thrum_rlib: Option<PathBuf> = None;

    for artifact in &artifacts {
        if artifact["reason"] == "build-script-executed" {
            for linked in artifact["linked_paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
            {
                links.insert(linked.to_owned());
            }
            continue;
        }
        if artifact["reason"] != "compiler-artifact" {
            continue;
        }
        for file in artifact["filenames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
        {
            let path = Path::new(file);
            if let Some(parent) = path.parent() {
                links.insert(format!("dependency={}", parent.display()));
            }
            if artifact["package_id"] == sdk_id {
                if path.extension().is_some_and(|ext| ext == "dylib") {
                    thrum_dylib = Some(path.to_owned());
                } else if path.extension().is_some_and(|ext| ext == "rlib") {
                    thrum_rlib = Some(path.to_owned());
                }
            }
            if game_rlib.is_none()
                && artifact["package_id"] == cargo.game["id"]
                && (has_kind(&artifact["target"], "lib") || has_kind(&artifact["target"], "rlib"))
                && path.extension().is_some_and(|ext| ext == "rlib")
            {
                game_rlib = Some(path.to_owned());
            }
        }
    }

    let thrum_dylib = thrum_dylib
        .or_else(|| {
            thrum_rlib
                .as_ref()
                .map(|rlib| rlib.with_extension("dylib"))
                .filter(|candidate| candidate.is_file())
        })
        .ok_or("Cargo did not emit libthrum.dylib for Mac two-part reload")?;
    let game_rlib = game_rlib.ok_or("Cargo did not emit an .rlib for the game library")?;

    let deps_dir = thrum_dylib
        .parent()
        .ok_or("libthrum.dylib has no parent directory")?;
    let fingerprint = engine_fingerprint(cargo, &compiler, &thrum_dylib)?;
    let host = target_dir.join(format!("host-{fingerprint}"));
    if !host.is_file() {
        link_host(
            &cargo.compiler,
            &target_dir,
            &host,
            &thrum_dylib,
            deps_dir,
            &sysroot_libdir,
            &links,
        )?;
    }

    let game_dylib = session.0.join(format!("game-gen{generation}.dylib"));
    link_game_dylib(
        &cargo.compiler,
        session,
        generation,
        &lib_name,
        &game_rlib,
        &thrum_dylib,
        deps_dir,
        &sysroot_libdir,
        &links,
        &game_dylib,
    )?;

    Ok(MacParts {
        host,
        game_dylib,
        units,
    })
}

fn ensure_wrapper(target_dir: &Path) -> Result<PathBuf> {
    let path = target_dir.join("rustc-wrapper.sh");
    let current = fs::read_to_string(&path).ok();
    if current.as_deref() != Some(WRAPPER_SCRIPT) {
        fs::write(&path, WRAPPER_SCRIPT)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(path)
}

fn target_libdir(compiler: &std::ffi::OsStr) -> std::io::Result<PathBuf> {
    let output = Command::new(compiler)
        .args(["--print", "target-libdir"])
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other("could not query rustc target-libdir"));
    }
    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim(),
    ))
}

fn link_host(
    compiler: &std::ffi::OsStr,
    work: &Path,
    output: &Path,
    thrum_dylib: &Path,
    deps_dir: &Path,
    sysroot_libdir: &Path,
    links: &BTreeSet<String>,
) -> Result<()> {
    let src = work.join("mac_host_main.rs");
    let source = "fn main() -> thrum::Result {\n    let path = std::env::var_os(\"THRUM_DEV_GAME_DYLIB\").ok_or_else(|| thrum::Error::invalid(\"mac dev host\", \"THRUM_DEV_GAME_DYLIB is not set\"))?;\n    thrum::__dev_run_mac_host(std::path::Path::new(&path))\n}\n";
    if fs::read_to_string(&src).ok().as_deref() != Some(source) {
        fs::write(&src, source)?;
    }
    let staged = output.with_extension(format!("tmp-{}", std::process::id()));
    let mut rustc = Command::new(compiler);
    rustc
        .args([
            "--crate-name",
            "thrum_mac_reload_host",
            "--crate-type",
            "bin",
            "--edition",
            "2024",
            "-C",
            "prefer-dynamic",
            "--extern",
        ])
        .arg(format!("thrum={}", thrum_dylib.display()))
        .arg("-C")
        .arg(format!("link-arg=-Wl,-rpath,{}", deps_dir.display()))
        .arg("-C")
        .arg(format!("link-arg=-Wl,-rpath,{}", sysroot_libdir.display()));
    for link in links {
        rustc.args(["-L", link]);
    }
    rustc.arg("-o").arg(&staged).arg(&src);
    let out = rustc.output()?;
    if !out.status.success() {
        drop(fs::remove_file(&staged));
        return Err(format!(
            "failed to link Mac reload host:\n{}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    fs::rename(&staged, output)?;
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "rustc link command parameters for one game reload generation"
)]
fn link_game_dylib(
    compiler: &std::ffi::OsStr,
    session: &Session,
    generation: u64,
    lib_name: &str,
    game_rlib: &Path,
    thrum_dylib: &Path,
    deps_dir: &Path,
    sysroot_libdir: &Path,
    links: &BTreeSet<String>,
    output: &Path,
) -> Result<()> {
    let src = session.0.join(format!("game_shim_{generation}.rs"));
    fs::write(
        &src,
        format!(
            "#[unsafe(no_mangle)]\npub extern \"C\" fn __thrum_dev_build_game() {{\n    thrum::__dev_deliver_game({lib_name}::game());\n}}\n"
        ),
    )?;
    let mut rustc = Command::new(compiler);
    rustc
        .args([
            "--crate-name",
            &format!("thrum_reload_game_{generation}"),
            // The host looks up one C entry point. Nothing links against
            // this generation as a Rust crate. Keep the engine dynamic but
            // leave Rust metadata and private exports out of the game image.
            "--crate-type",
            "cdylib",
            "--edition",
            "2024",
            "-C",
            "prefer-dynamic",
            "--extern",
        ])
        .arg(format!("{lib_name}={}", game_rlib.display()))
        .arg("--extern")
        .arg(format!("thrum={}", thrum_dylib.display()))
        .arg("-C")
        .arg(format!("link-arg=-Wl,-rpath,{}", deps_dir.display()))
        .arg("-C")
        .arg(format!("link-arg=-Wl,-rpath,{}", sysroot_libdir.display()));
    for link in links {
        rustc.args(["-L", link]);
    }
    rustc.arg("-o").arg(output).arg(&src);
    let out = rustc.output()?;
    if !out.status.success() {
        return Err(format!(
            "failed to link rebuilt game dylib:\n{}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

// A changed engine needs its own host. Validate the candidate there with
// no device before retiring the running process.
pub(super) fn preflight(
    cargo: &Cargo<'_>,
    parts: &MacParts,
    pass: &serde_json::Value,
) -> Result<()> {
    let mut check = Command::new(&parts.host);
    cargo.assets.apply(&mut check);
    let output = check
        .current_dir(cargo.directory)
        .env("THRUM_DEV_GAME_DYLIB", &parts.game_dylib)
        .arg("--thrum-check-candidate")
        .arg(pass.to_string())
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "startup refused: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}
