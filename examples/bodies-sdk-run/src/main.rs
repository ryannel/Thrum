//! Command-line launch for the SDK bodies across native targets.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let count = args.first().ok_or("rock count required")?.parse()?;
    let ticks = args.get(1).ok_or("tick count required")?.parse()?;
    let straight = args.iter().any(|arg| arg == "--straight");
    writeln!(
        io::stdout().lock(),
        "{}",
        bodies_sdk_run::trace(count, ticks, straight, false, false, false, false)
    )?;
    Ok(())
}
