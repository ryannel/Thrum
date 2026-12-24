//! Command-line launch for the walkers across native targets, and what a run of the square looks
//! like in numbers.

use std::io::{self, Write};

use walkers3d_sdk::{judge::Judge, rehearsal::Run};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn main() -> Outcome {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let count = args
        .first()
        .ok_or("a number of people is required")?
        .parse()?;
    if args.iter().any(|arg| arg == "costs") {
        writeln!(
            io::stdout().lock(),
            "{}",
            walkers3d_sdk_run::costs(count, 600)
        )?;
        return Ok(());
    }
    let ticks = args.get(1).ok_or("tick count required")?.parse()?;
    if args.iter().any(|arg| arg == "judge") {
        return judge(count, ticks);
    }
    let straight = args.iter().any(|arg| arg == "--straight");
    writeln!(
        io::stdout().lock(),
        "{}",
        walkers3d_sdk_run::trace(count, ticks, straight, false, false, false, false)
    )?;
    Ok(())
}

/// Print the worst that a run showed, a minute at a time.
fn judge(people: u32, ticks: u32) -> Outcome {
    let mut run = Run::new(people)?;
    let mut judge = Judge::default();
    for tick in 1..=ticks {
        run.step(false)?;
        judge.look(&mut run)?;
        if tick % 3_600 == 0 || tick == ticks {
            writeln!(io::stdout().lock(), "{tick:6} {:?}", judge.worst)?;
        }
    }
    Ok(())
}
