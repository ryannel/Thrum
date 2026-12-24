//! The Windows workspace type-check `./dev check` runs on macOS, and the stand-in C and C++
//! toolchain it shares with `scripts/check_cross_target.sh`.
//!
//! The workspace's C and C++ build scripts cannot cross-compile from a Mac, so `cc` gets a
//! compiler and an archiver that write empty outputs, and `bindgen` gets the SDK's libc++ headers
//! with Apple's availability markup turned off. `cc` and `bindgen` rerun their build scripts when
//! `CC_*`, `CXX_*`, `AR_*` or `BINDGEN_EXTRA_CLANG_ARGS` change, so the stand-ins live in one
//! deterministic folder outside the checkout and an unchanged entry is never rewritten: a warm
//! check then executes no build script.

use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use crate::TaskResult;

/// The target `./dev check` type-checks on macOS. Windows has neither Apple's nor Unix's
/// libraries, so one check catches both kinds of platform leak in un-gated code.
pub(crate) const WINDOWS: &str = "x86_64-pc-windows-msvc";

/// The targets the stand-ins serve, as their `cc` environment suffixes.
const SHIMMED: [&str; 2] = ["x86_64_unknown_linux_gnu", "x86_64_pc_windows_msvc"];

/// A compiler that writes an empty file wherever it was asked for output (-o FILE, or MSVC's -Fo).
const FAKE_CC: &str = r#"#!/usr/bin/env bash
out=""; prev=""
for a in "$@"; do
  if [ "$prev" = "-o" ]; then out="$a"; fi
  case "$a" in -Fo*|/Fo*) out="${a:3}";; esac
  prev="$a"
done
if [ -n "$out" ]; then : >"$out"; fi
exit 0
"#;

/// An archiver that writes an archive with no members. A compiler cache reads each archive it is
/// given, so an empty file won't do.
const FAKE_AR: &str = r#"#!/usr/bin/env bash
for a in "$@"; do
  case "$a" in
    -out:*|/OUT:*|/out:*) printf '!<arch>\n' >"${a#*:}"; exit 0;;
    *.a|*.lib) printf '!<arch>\n' >"$a"; exit 0;;
  esac
done
exit 0
"#;

/// Runs rustc through the caller's `RUSTC_WRAPPER` under a name `cc` does not know. Given
/// `sccache` by name, `cc` also wraps the C compiler with it, and `sccache` refuses the stand-in.
const RUSTC_CACHE: &str = "#!/bin/sh\nexec \"$THRUM_RUSTC_WRAPPER\" \"$@\"\n";

/// Tool names build scripts look up on `PATH`, each a link to the stand-in compiler.
const LINKED_TOOLS: [&str; 3] = ["x86_64-linux-gnu-gcc", "x86_64-linux-gnu-g++", "ml64.exe"];

const AVAILABILITY_ON: &str = "#define _LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS 1";
const AVAILABILITY_OFF: &str = "#define _LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS 0";

/// The stand-ins' folder: `thrum-cross-target-shims` under `TMPDIR` (per user on macOS), or
/// `/tmp` without one. The same for every checkout, run and module build cache.
pub(crate) fn shim_dir() -> PathBuf {
    let base = env::var("TMPDIR")
        .ok()
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| "/tmp".to_owned());
    Path::new(base.trim_end_matches('/')).join("thrum-cross-target-shims")
}

/// The SDK's `__config_site` with Apple's availability markup turned off.
fn config_site_without_availability(sdk_config_site: &str) -> String {
    let mut text = String::with_capacity(sdk_config_site.len());
    for line in sdk_config_site.split_inclusive('\n') {
        let (body, end) = line
            .strip_suffix('\n')
            .map_or((line, ""), |body| (body, "\n"));
        text.push_str(if body == AVAILABILITY_ON {
            AVAILABILITY_OFF
        } else {
            body
        });
        text.push_str(end);
    }
    text
}

/// A name for a temporary entry in `dir`, unique to this process and entry.
fn temporary(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(
        ".{}.{}.tmp",
        name.replace('/', "_"),
        std::process::id()
    ))
}

/// Writes `contents` at `dir/name` unless it already holds them with `mode`: through a temporary
/// entry renamed into place, so a concurrent run never sees a partial file. Returns whether it
/// wrote.
fn put_file(dir: &Path, name: &str, contents: &[u8], mode: u32) -> io::Result<bool> {
    let path = dir.join(name);
    if let Ok(metadata) = fs::symlink_metadata(&path)
        && metadata.is_file()
        && metadata.permissions().mode() & 0o777 == mode
        && fs::read(&path).is_ok_and(|existing| existing == contents)
    {
        return Ok(false);
    }
    let staged = temporary(dir, name);
    let written = (|| {
        let mut file = fs::File::create(&staged)?;
        file.write_all(contents)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        fs::rename(&staged, &path)
    })();
    if written.is_err() {
        drop(fs::remove_file(&staged));
    }
    written.map(|()| true)
}

/// Points `dir/name` at `to` unless it already does, through a temporary link renamed into place.
/// Returns whether it wrote.
fn put_link(dir: &Path, name: &str, to: &Path) -> io::Result<bool> {
    let path = dir.join(name);
    if fs::read_link(&path).is_ok_and(|existing| existing == to) {
        return Ok(false);
    }
    let staged = temporary(dir, name);
    drop(fs::remove_file(&staged));
    let written = symlink(to, &staged).and_then(|()| fs::rename(&staged, &path));
    if written.is_err() {
        drop(fs::remove_file(&staged));
    }
    written.map(|()| true)
}

/// Brings every stand-in in `dir` up to date, writing only a missing or changed entry. Returns how
/// many it wrote.
pub(crate) fn prepare(dir: &Path, sdk_config_site: &str) -> io::Result<usize> {
    fs::create_dir_all(dir.join("libcxx"))?;
    let mut written = 0;
    written += usize::from(put_file(dir, "fakecc", FAKE_CC.as_bytes(), 0o755)?);
    written += usize::from(put_file(dir, "fakear", FAKE_AR.as_bytes(), 0o755)?);
    written += usize::from(put_file(dir, "rustc-cache", RUSTC_CACHE.as_bytes(), 0o755)?);
    let cc = dir.join("fakecc");
    for tool in LINKED_TOOLS {
        written += usize::from(put_link(dir, tool, &cc)?);
    }
    let config_site = config_site_without_availability(sdk_config_site);
    written += usize::from(put_file(
        dir,
        "libcxx/__config_site",
        config_site.as_bytes(),
        0o644,
    )?);
    Ok(written)
}

/// Variables, each a name and value.
pub(crate) type Environment = Vec<(String, String)>;

/// The variables that point `cc` and `bindgen` at the stand-ins in `dir`, for the SDK at `sdk`.
pub(crate) fn environment(dir: &Path, sdk: &Path) -> Environment {
    let mut vars = Vec::new();
    let cc = dir.join("fakecc").display().to_string();
    let ar = dir.join("fakear").display().to_string();
    for target in SHIMMED {
        vars.push((format!("CC_{target}"), cc.clone()));
        vars.push((format!("CXX_{target}"), cc.clone()));
        vars.push((format!("AR_{target}"), ar.clone()));
    }
    let sdk = sdk.display();
    vars.push((
        "BINDGEN_EXTRA_CLANG_ARGS".to_owned(),
        format!(
            "-isystem {}/libcxx -isystem {sdk}/usr/include/c++/v1 -isystem {sdk}/usr/include -Wno-everything",
            dir.display()
        ),
    ));
    vars
}

/// The variables that send rustc through the caller's `wrapper` by way of the stand-in in `dir`.
fn wrapper_environment(dir: &Path, wrapper: Option<OsString>) -> Vec<(&'static str, OsString)> {
    wrapper
        .filter(|wrapper| !wrapper.is_empty())
        .map_or_else(Vec::new, |wrapper| {
            vec![
                ("THRUM_RUSTC_WRAPPER", wrapper),
                ("RUSTC_WRAPPER", dir.join("rustc-cache").into_os_string()),
            ]
        })
}

fn sdk_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let output = Command::new("xcrun").arg("--show-sdk-path").output()?;
    if !output.status.success() {
        return Err("xcrun --show-sdk-path failed; install the Xcode command-line tools".into());
    }
    Ok(PathBuf::from(String::from_utf8(output.stdout)?.trim_end()))
}

/// Prepares the stand-ins and returns their folder and variables.
pub(crate) fn prepared() -> Result<(PathBuf, Environment), Box<dyn std::error::Error>> {
    let sdk = sdk_path()?;
    let config_site = fs::read_to_string(sdk.join("usr/include/c++/v1/__config_site"))?;
    let dir = shim_dir();
    prepare(&dir, &config_site)?;
    let vars = environment(&dir, &sdk);
    Ok((dir, vars))
}

/// The rustc beside the Cargo that built this tool, which `./dev` takes from the toolchain `rust-toolchain.toml` names.
fn rustc() -> PathBuf {
    let beside = Path::new(env!("CARGO")).with_file_name("rustc");
    if beside.is_file() {
        beside
    } else {
        PathBuf::from("rustc")
    }
}

/// The step `type-check, windows`: every target of every workspace package for Windows, nothing
/// linked, warnings allowed.
pub(crate) fn check_windows() -> TaskResult {
    let libdir = Command::new(rustc())
        .args(["--print", "target-libdir", "--target", WINDOWS])
        .output()?;
    let installed = libdir.status.success()
        && Path::new(String::from_utf8_lossy(&libdir.stdout).trim_end()).is_dir();
    if !installed {
        return Err(format!(
            "the {WINDOWS} standard library is not installed; run: rustup target add {WINDOWS}"
        )
        .into());
    }
    let (dir, vars) = prepared()?;
    let wrapper = wrapper_environment(&dir, env::var_os("RUSTC_WRAPPER"));
    let path = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths(std::iter::once(dir).chain(env::split_paths(&path)))?;
    let status = crate::lane::status(
        crate::cargo_command()
            .args([
                "check",
                "--locked",
                "--offline",
                "--workspace",
                "--all-targets",
                "--target",
                WINDOWS,
            ])
            .envs(vars)
            .envs(wrapper)
            .env("PATH", path),
    )?;
    if !status.success() {
        return Err(format!(
            "the Windows type-check failed ({status}): un-gated code uses an Apple-only or Unix-only item; gate it or give the other platforms a path"
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
