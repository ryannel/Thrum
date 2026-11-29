//! Mac listening room. The ordinary launch opens the default audible output.

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    mac::run()
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::io::Result<()> {
    use std::io::Write;
    writeln!(
        std::io::stderr().lock(),
        "The native listening room requires macOS. See docs/SOUND.md for the Chrome launch."
    )
}
