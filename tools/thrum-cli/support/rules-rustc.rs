//! Cargo compiler wrapper that also emits a library for the selected game binary.

use std::{
    env,
    ffi::OsString,
    io,
    process::{Command, ExitCode},
};

fn main() -> io::Result<ExitCode> {
    let mut arguments = env::args_os().skip(1);
    let compiler = arguments
        .next()
        .ok_or_else(|| io::Error::other("missing rustc path"))?;
    let mut arguments: Vec<_> = arguments.collect();
    let marker = env::var_os("THRUM_RULES_PROBE_CFG");
    let selected = arguments
        .iter()
        .position(|argument| Some(argument) == marker.as_ref());
    if let Some(index) = selected {
        arguments.remove(index);
    }
    let status = Command::new(&compiler).args(&arguments).status()?;
    if !status.success() {
        return Ok(ExitCode::FAILURE);
    }
    if selected.is_some() {
        let output = env::var_os("THRUM_RULES_PROBE_LIBRARY")
            .ok_or_else(|| io::Error::other("missing probe library path"))?;
        let status = Command::new(compiler)
            .args(library_arguments(&arguments))
            .args(["--crate-type=rlib", "--emit=link", "--cap-lints=allow"])
            .args([OsString::from("-o"), output])
            .status()?;
        if !status.success() {
            return Ok(ExitCode::FAILURE);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn library_arguments(arguments: &[OsString]) -> Vec<&OsString> {
    let mut kept = Vec::new();
    let mut arguments = arguments.iter().peekable();
    while let Some(argument) = arguments.next() {
        let option = argument.to_string_lossy();
        if option == "--crate-type"
            || option == "--out-dir"
            || (option == "-C"
                && arguments.peek().is_some_and(|value| {
                    let value = value.to_string_lossy();
                    value.starts_with("extra-filename=") || value.starts_with("incremental=")
                }))
        {
            arguments.next();
        } else if !option.starts_with("--emit=") && !option.starts_with("--json=") {
            kept.push(argument);
        }
    }
    kept
}
