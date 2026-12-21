//! Plain executable used on the Mac and through `simctl spawn`.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let output = match arguments.next().as_deref() {
        None | Some("run") => deformables_run::run_wp1_fixtures(),
        Some("costs") => deformables_run::run_wp1_costs() + "\n",
        Some("table") => deformables_run::run_wp1_table(),
        Some(command) => return Err(format!("unknown deformables-run command {command}").into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
