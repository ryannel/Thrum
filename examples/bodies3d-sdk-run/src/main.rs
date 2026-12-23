//! Command-line launch for the 3D yard across native targets, and the cost of a heap of crates.

use std::{
    io::{self, Write},
    time::Instant,
};

use bodies3d_sdk::rehearsal::awake_and_asleep;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn main() -> Outcome {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let count = args.first().ok_or("loose count required")?.parse()?;
    if args.iter().any(|arg| arg == "costs") {
        return costs(count);
    }
    let ticks = args.get(1).ok_or("tick count required")?.parse()?;
    let straight = args.iter().any(|arg| arg == "--straight");
    writeln!(
        io::stdout().lock(),
        "{}",
        bodies3d_sdk_run::trace(count, ticks, straight, false, false, false, false)
    )?;
    Ok(())
}

/// Print what a whole game tick costs, half a second at a time, as crates fall, land and sleep.
/// The least tick is what the work costs, and the median also shows what else the machine ran.
fn costs(crates: u32) -> Outcome {
    let mut game = bodies3d_sdk::heap(crates).test()?;
    let mut out = io::stdout().lock();
    writeln!(out, "seconds  awake  asleep  least ms  median ms  most ms")?;
    for half in 0..12_u32 {
        let mut times = Vec::new();
        for _ in 0..30 {
            let start = Instant::now();
            game.step()?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let (awake, asleep) = awake_and_asleep(&mut game)?;
        writeln!(
            out,
            "{:7.1}  {awake:5}  {asleep:6}  {:8.3}  {:9.3}  {:7.3}",
            f64::from(half + 1) / 2.0,
            times[0],
            times[15],
            times[29],
        )?;
    }
    Ok(())
}
