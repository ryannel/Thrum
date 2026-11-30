//! Track the repository's portable profile as an input to rule-source fingerprints.

use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    const PROFILE: &str = "../../.config/sim2d-profile/clippy.toml";
    println!("cargo:rerun-if-changed={PROFILE}");
    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or(io::Error::other("missing OUT_DIR"))?);
    fs::copy(PROFILE, output.join("portable-profile.toml"))?;
    Ok(())
}
