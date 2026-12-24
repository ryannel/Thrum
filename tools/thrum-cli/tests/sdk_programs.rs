//! The SDK's programs that these tests start.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// The program that `build_sdk_programs.py` names with `variable`. cargo-nextest has run the script
/// before the case starts. Without it the case runs the script itself.
pub(super) fn sdk_program(variable: &str) -> PathBuf {
    if let Some(program) = std::env::var_os(variable) {
        return program.into();
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/build_sdk_programs.py");
    let output = Command::new("python3").arg(script).output();
    let output = output.expect("build the SDK's programs");
    let failed = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{failed}");
    let lines = String::from_utf8(output.stdout).expect("UTF-8 paths");
    let mut named = lines.lines().filter_map(|line| line.split_once('='));
    let found = named.find(|(name, _)| *name == variable);
    found.expect("a program the script names").1.into()
}
