//! Cargo compiler wrapper that also emits a library for the selected game binary.

use std::{
    env,
    ffi::OsString,
    io,
    process::{Command, ExitCode},
};

/// The compiler, called through the person's own wrapper, such as sccache, when they have one. The
/// game's own crate goes straight to the compiler, as in `compiler-wrapper.sh`.
fn compile(compiler: &OsString) -> Command {
    let own = env::var_os("CARGO_PRIMARY_PACKAGE").is_some();
    let next = env::var_os("THRUM_NEXT_WRAPPER").filter(|wrapper| !own && !wrapper.is_empty());
    match next {
        Some(wrapper) => {
            let mut command = Command::new(wrapper);
            command.arg(compiler);
            command
        }
        None => Command::new(compiler),
    }
}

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
    let status = compile(&compiler).args(&arguments).status()?;
    if !status.success() {
        return Ok(ExitCode::FAILURE);
    }
    if selected.is_some() {
        let output = env::var_os("THRUM_RULES_PROBE_LIBRARY")
            .ok_or_else(|| io::Error::other("missing probe library path"))?;
        let status = compile(&compiler)
            .args(library_arguments(&arguments))
            .args(["--crate-type=rlib", "--emit=link", "--cap-lints=allow"])
            .args([OsString::from("-o"), output.clone()])
            .status()?;
        if !status.success() {
            return Ok(ExitCode::FAILURE);
        }
        // Name the binary this library was compiled with, so the check can tell when Cargo finds
        // that binary fresh whether this library is still the one its last compile wrote.
        if let Some(binary) = binary(&arguments) {
            std::fs::write(
                std::path::Path::new(&output).with_extension("unit"),
                binary.as_encoded_bytes(),
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn binary(arguments: &[OsString]) -> Option<OsString> {
    let value = |name: &str| {
        let mut found = None;
        let mut arguments = arguments.iter();
        while let Some(argument) = arguments.next() {
            let argument = argument.to_string_lossy();
            let joined = argument
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('='));
            if let Some(value) = joined {
                found = Some(value.to_owned());
            } else if argument == name {
                found = arguments
                    .next()
                    .map(|value| value.to_string_lossy().into_owned());
            } else if name.starts_with("-C") && argument == "-C" {
                if let Some(next) = arguments.next() {
                    let next = next.to_string_lossy();
                    if let Some(value) = next
                        .strip_prefix(&name[2..])
                        .and_then(|rest| rest.strip_prefix('='))
                    {
                        found = Some(value.to_owned());
                    }
                }
            }
        }
        found
    };
    let folder = value("--out-dir")?;
    let name = value("--crate-name")?;
    let extra = value("-Cextra-filename").unwrap_or_default();
    let mut path = std::path::PathBuf::from(folder);
    path.push(format!("{name}{extra}{}", env::consts::EXE_SUFFIX));
    Some(path.into_os_string())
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
