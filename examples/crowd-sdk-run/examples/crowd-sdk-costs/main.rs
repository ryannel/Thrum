//! Release cost measurement executable for the two crowds.

#[cfg(target_os = "macos")]
mod costs;

#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: thrum_test_support::CountingAllocator = thrum_test_support::CountingAllocator;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, Write};

    let args: Vec<_> = std::env::args().skip(1).collect();
    let count = args.first().ok_or("body count required")?.parse()?;
    let row = match args.get(1).map(String::as_str) {
        Some("sdk") => costs::measure(count, None)?,
        Some("reference") => costs::reference(count)?,
        Some("capacity") => costs::measure(
            count,
            Some(args.get(2).ok_or("capacity required")?.parse()?),
        )?,
        _ => return Err("expected sdk, reference or capacity".into()),
    };
    writeln!(io::stdout().lock(), "{row}")?;
    Ok(())
}
