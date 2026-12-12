//! Rustdoc stand-in for the rules check: lets the one rustdoc process that documents the game
//! use JSON output, without putting `RUSTC_BOOTSTRAP` in Cargo's environment.

use std::{
    env,
    io,
    process::{Command, ExitCode},
};

fn main() -> io::Result<ExitCode> {
    let rustdoc = env::var_os("THRUM_RULES_RUSTDOC")
        .ok_or_else(|| io::Error::other("missing THRUM_RULES_RUSTDOC"))?;
    let game = env::var_os("THRUM_RULES_BOOTSTRAP")
        .ok_or_else(|| io::Error::other("missing THRUM_RULES_BOOTSTRAP"))?;
    let status = Command::new(rustdoc)
        .args(env::args_os().skip(1))
        .env("RUSTC_BOOTSTRAP", game)
        .status()?;
    Ok(status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from))
}
