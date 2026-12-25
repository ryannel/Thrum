//! Use the binding generator for the game's resolved SDK, including when
//! two games need different versions on the same development machine.
use crate::fs::Run as _;
use crate::{Result, refusal::Refusal};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone)]
pub(crate) struct Tool {
    program: PathBuf,
    version: String,
    cargo_home: Option<PathBuf>,
}

fn installed(program: &Path) -> Option<String> {
    let output = Command::new(program).arg("--version").run_and_read().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

impl Tool {
    pub(crate) fn check(compiler: &OsStr, version: &str, home: Option<&Path>) -> Result<Self> {
        let target = Command::new(compiler)
            .args([
                "--print",
                "target-libdir",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .run_and_read()?;
        let library = String::from_utf8_lossy(&target.stdout);
        if !target.status.success() || !Path::new(library.trim()).is_dir() {
            return Err(Refusal::new("missing-tool", "missing the wasm32-unknown-unknown Rust target. Install it with rustup target add wasm32-unknown-unknown").into());
        }
        let home = home.filter(|dir| dir.is_absolute());
        Ok(Self {
            program: select(version, home)?,
            version: version.into(),
            cargo_home: home.map(Path::to_owned),
        })
    }

    pub(crate) fn command(&self, version: &str) -> Result<Command> {
        // Ordinary saves use the preflight selection. A manifest or lock
        // change can legitimately switch the binding generator mid-session.
        if self.version == version {
            Ok(Command::new(&self.program))
        } else {
            Ok(Command::new(select(version, self.cargo_home.as_deref())?))
        }
    }
}

fn select(version: &str, home: Option<&Path>) -> Result<PathBuf> {
    // The Cargo version supplies one directory name and a shell argument.
    if !version.starts_with(|c: char| c.is_ascii_digit())
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
    {
        return Err("invalid wasm-bindgen version in Cargo metadata".into());
    }
    let matches = |s: &str| s.split_whitespace().nth(1) == Some(version);
    let default = PathBuf::from("wasm-bindgen");
    let found = installed(&default);
    if found.as_deref().is_some_and(matches) {
        return Ok(default);
    }

    // Never search the game or its target directory for an executable.
    let root = if let Some(home) = home {
        let bin = home
            .join("thrum/web")
            .join(version)
            .join("bin")
            .join(format!("wasm-bindgen{}", std::env::consts::EXE_SUFFIX));
        if installed(&bin).as_deref().is_some_and(matches) {
            return Ok(bin);
        }
        format!(r#" --root "${{CARGO_HOME:-$HOME/.cargo}}/thrum/web/{version}""#)
    } else {
        String::new()
    };
    let install = format!(
        "cargo install wasm-bindgen-cli --version {version} --locked --bin wasm-bindgen{root}"
    );
    let why = found.map_or_else(
        || "missing wasm-bindgen".into(),
        |other| format!("the game resolved wasm-bindgen {version}, but found {other}"),
    );
    Err(Refusal::new(
        "missing-tool",
        format!("{why}. Install the matching tool with {install}"),
    )
    .into())
}
