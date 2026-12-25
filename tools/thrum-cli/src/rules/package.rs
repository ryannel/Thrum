//! Cargo tracks the selected game's code key through its rules declaration.
//! A separate local rules package does not contain that declaration. Give
//! those builds their own Cargo output and invalidate just the package on a
//! new source revision, including a copy with the original modification time.
use super::{Cargo, Result, text};
use crate::fs::{self, Run as _};
use std::{
    fs::File,
    io::{ErrorKind, Read, Seek, Write},
    path::Path,
    process::Command,
};

pub(crate) struct Inputs {
    pub(crate) game: String,
    pub(crate) rules: Option<[u8; 32]>,
}

pub(crate) enum Output {
    Mac,
    WebLibrary,
    WebBinary,
}

impl Output {
    pub(crate) fn configure(
        self,
        cargo: &Cargo<'_>,
        inputs: Option<&Inputs>,
        build: &mut Command,
    ) -> Result<Option<File>> {
        let name = match self {
            Self::Mac => "thrum-mac-reload",
            Self::WebLibrary => "thrum-web-library",
            Self::WebBinary => "thrum-web-binary",
        };
        let root = Path::new(text(cargo.metadata, "target_directory")?);
        let Some(key) = inputs.and_then(|inputs| inputs.rules) else {
            if !matches!(self, Self::WebBinary) {
                build.arg("--target-dir").arg(root.join(name));
            }
            return Ok(None);
        };

        let target = root.join("thrum-rules").join(name);
        // A shared build.build-dir can point outside target-dir. Keep
        // intermediate artifacts private too, for both commands.
        build
            .env("CARGO_BUILD_BUILD_DIR", &target)
            .arg("--target-dir")
            .arg(&target);
        refresh(cargo, &target, key, !matches!(self, Self::Mac)).map(Some)
    }
}

// Keep the lock across invalidation and Cargo's build. The marker
// means that all prior package outputs were discarded. A lease prebuild
// can end inside Cargo, before the CLI can validate a candidate.
pub(super) fn refresh(cargo: &Cargo<'_>, target: &Path, key: [u8; 32], wasm: bool) -> Result<File> {
    let parent = target.parent().ok_or("missing private rules cache")?;
    fs::create_dir_all(parent)?;
    let inputs = target.with_extension("inputs");
    if parent.is_symlink() || target.is_symlink() || inputs.is_symlink() {
        return Err("the private rules cache must not be a symbolic link".into());
    }
    let mut marker = fs::open_as(
        inputs,
        File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true),
    )?;
    marker.lock()?;
    let mut previous = [0; 32];
    let changed = match marker.read_exact(&mut previous) {
        Ok(()) => previous != key,
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => true,
        Err(error) => return Err(error.into()),
    };
    if changed {
        // Let Cargo manage and validate the private directory. Never
        // clean the project's usual target or change a source timestamp.
        if target.try_exists()? {
            let (_, package) = cargo
                .rules_package()?
                .ok_or("missing local rules package")?;
            let mut clean = cargo.command("clean");
            clean
                .env("CARGO_BUILD_BUILD_DIR", target)
                .args([
                    "--locked",
                    "--profile",
                    "dev",
                    "--package",
                    text(package, "name")?,
                ])
                .arg("--target-dir")
                .arg(target);
            if wasm {
                clean.args(["--target", "wasm32-unknown-unknown"]);
            }
            let result = clean.run_and_read()?;
            if !result.status.success() {
                return Err(format!(
                    "could not refresh the private rules cache: {}",
                    String::from_utf8_lossy(&result.stderr)
                )
                .into());
            }
        }
        marker.set_len(0)?;
        marker.rewind()?;
        marker.write_all(&key)?;
    }
    Ok(marker)
}
