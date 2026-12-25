//! Release cost measurement executable for the shapes of game in `shapes`. It draws nothing.
//!
//! `capacity-costs room <entities> <capacity>`, `still <entities>`, `queries <colliders>`,
//! `rules <movers> [between]` and `level <pieces>` each print one JSON row. `times <n>` before them
//! does it so often, for a profiler to have something to sample.

#[cfg(target_os = "macos")]
mod shapes;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, Write};

    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let times = if args.first().is_some_and(|word| word == "times") {
        args.drain(..2)
            .nth(1)
            .ok_or("a count is required")?
            .parse()?
    } else {
        1
    };
    let count = args.get(1).ok_or("a count is required")?.parse()?;
    for _ in 0..times {
        let row = match args[0].as_str() {
            "room" => shapes::room(count, args.get(2).ok_or("a capacity is required")?.parse()?)?,
            "still" => shapes::still(count)?,
            "queries" => shapes::queries(count)?,
            "rules" => shapes::rules(count, args.get(2).map_or(Ok(0), |between| between.parse())?)?,
            "level" => shapes::level(count)?,
            _ => return Err("expected room, still, queries, rules or level".into()),
        };
        writeln!(io::stdout().lock(), "{row}")?;
    }
    Ok(())
}
