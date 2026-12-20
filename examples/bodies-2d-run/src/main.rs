//! Plain executable used on the Mac and through simctl spawn.
use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let count = args.first().ok_or("body count required")?.parse()?;
    if args.get(1).is_some_and(|arg| arg == "costs") {
        let settled = args.iter().any(|arg| arg == "--settled");
        writeln!(
            io::stdout().lock(),
            "{}",
            bodies_2d_run::bodies_costs(count, settled)
        )?;
        return Ok(());
    }
    let ticks = args.get(1).ok_or("tick count required")?.parse()?;
    let has = |flag| args.iter().any(|arg| arg == flag);
    let result = bodies_2d_run::trace(
        count,
        ticks,
        has("--straight"),
        has("--wire"),
        false,
        has("--mixed"),
        false,
    );
    writeln!(io::stdout().lock(), "{result}")?;
    Ok(())
}
