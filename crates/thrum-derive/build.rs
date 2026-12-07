//! Fingerprint this package for the simulation build identity.

fn main() {
    thrum_build_id::emit(&["src", "build.rs", "support/portable-profile.toml"], &[]);
}
